//! Reads the focused text field through Windows UI Automation (the Windows
//! counterpart of the macOS Accessibility API) and finds where the caret is.

use windows::core::{Interface, BSTR};
use windows::Win32::Foundation::{BOOL, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, SAFEARRAY,
};
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetUBound, SafeArrayUnaccessData,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, GUITHREADINFO,
};

/// Where to draw: right after the caret (inline), or under the field (mirror)
/// when the app doesn't tell us where its caret is.
#[derive(Clone, Copy, Debug)]
pub enum Anchor {
    Caret(RECT),
    Below(RECT),
}

pub struct FieldInfo {
    pub before: String,
    pub anchor: Anchor,
    pub process: String,
}

pub enum Skip {
    NoFocus,
    NotEditable,
    Password,
}

pub struct Reader {
    uia: IUIAutomation,
}

impl Reader {
    pub fn new() -> windows::core::Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            Ok(Reader { uia })
        }
    }

    pub fn read(&self, max_chars: i32) -> Result<FieldInfo, Skip> {
        unsafe {
            let el = self.uia.GetFocusedElement().map_err(|_| Skip::NoFocus)?;
            if el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false) {
                return Err(Skip::Password);
            }
            let ctype = el.CurrentControlType().unwrap_or_default();
            let value: Option<IUIAutomationValuePattern> =
                el.GetCurrentPatternAs(UIA_ValuePatternId).ok();
            let read_only = value
                .as_ref()
                .and_then(|v| v.CurrentIsReadOnly().ok())
                .map(|b| b.as_bool())
                .unwrap_or(false);
            if read_only {
                return Err(Skip::NotEditable);
            }
            let has_sys_caret = system_caret().is_some();
            let editable = ctype == UIA_EditControlTypeId
                || (ctype == UIA_DocumentControlTypeId && (value.is_some() || has_sys_caret));
            if !editable {
                return Err(Skip::NotEditable);
            }

            let pid = el.CurrentProcessId().unwrap_or(0) as u32;
            let process = process_name(pid);

            // Best source: a text range at the caret (TextPattern2), then the
            // selection (TextPattern), then the whole value (ValuePattern).
            let caret_range = caret_range(&el);
            let before = match &caret_range {
                Some(r) => text_before(r, max_chars),
                None => None,
            }
            .or_else(|| {
                let v = value.as_ref()?.CurrentValue().ok()?.to_string();
                Some(last_chars(&v, max_chars as usize))
            })
            .ok_or(Skip::NotEditable)?;

            let anchor = if let Some(r) = system_caret() {
                Anchor::Caret(r)
            } else if let Some(r) = caret_range.as_ref().and_then(|r| caret_rect_from_range(r)) {
                Anchor::Caret(r)
            } else {
                let b = el.CurrentBoundingRectangle().unwrap_or_default();
                Anchor::Below(b)
            };

            Ok(FieldInfo { before, anchor, process })
        }
    }
}

unsafe fn caret_range(el: &IUIAutomationElement) -> Option<IUIAutomationTextRange> {
    if let Ok(tp2) = el.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) {
        let mut active = BOOL(0);
        if let Ok(r) = tp2.GetCaretRange(&mut active) {
            return Some(r);
        }
    }
    let tp = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
    let sel = tp.GetSelection().ok()?;
    if sel.Length().ok()? < 1 {
        return None;
    }
    let r = sel.GetElement(0).ok()?;
    // Collapse the selection to its end, where typing continues.
    let _ = r.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &r, TextPatternRangeEndpoint_End);
    Some(r)
}

unsafe fn text_before(caret: &IUIAutomationTextRange, max_chars: i32) -> Option<String> {
    let r = caret.Clone().ok()?;
    let _ = r.MoveEndpointByRange(TextPatternRangeEndpoint_Start, caret, TextPatternRangeEndpoint_Start);
    let _ = r.MoveEndpointByRange(TextPatternRangeEndpoint_End, caret, TextPatternRangeEndpoint_Start);
    r.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -max_chars).ok()?;
    let t: BSTR = r.GetText(-1).ok()?;
    Some(t.to_string())
}

/// Caret position from the character just before it: its right edge.
unsafe fn caret_rect_from_range(caret: &IUIAutomationTextRange) -> Option<RECT> {
    if let Some(r) = rects(caret).and_then(|v| v.last().copied()) {
        if r.bottom > r.top {
            return Some(RECT { left: r.left, top: r.top, right: r.left + 1, bottom: r.bottom });
        }
    }
    let prev = caret.Clone().ok()?;
    prev.MoveEndpointByRange(TextPatternRangeEndpoint_End, caret, TextPatternRangeEndpoint_Start).ok()?;
    prev.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -1).ok()?;
    let r = rects(&prev)?.last().copied()?;
    if r.bottom <= r.top {
        return None;
    }
    Some(RECT { left: r.right, top: r.top, right: r.right + 1, bottom: r.bottom })
}

unsafe fn rects(range: &IUIAutomationTextRange) -> Option<Vec<RECT>> {
    let sa: *mut SAFEARRAY = range.GetBoundingRectangles().ok()?;
    if sa.is_null() {
        return None;
    }
    let mut out = Vec::new();
    if let Ok(ub) = SafeArrayGetUBound(sa, 1) {
        let n = (ub + 1) as usize;
        let mut data: *mut core::ffi::c_void = std::ptr::null_mut();
        if SafeArrayAccessData(sa, &mut data).is_ok() {
            let d = std::slice::from_raw_parts(data as *const f64, n);
            for c in d.chunks_exact(4) {
                out.push(RECT {
                    left: c[0] as i32,
                    top: c[1] as i32,
                    right: (c[0] + c[2]) as i32,
                    bottom: (c[1] + c[3]) as i32,
                });
            }
            let _ = SafeArrayUnaccessData(sa);
        }
    }
    let _ = SafeArrayDestroy(sa);
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// The classic Win32 caret, which Notepad, Office and Chromium all keep up to date.
pub fn system_caret() -> Option<RECT> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return None;
        }
        let tid = GetWindowThreadProcessId(fg, None);
        let mut gti = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(tid, &mut gti).ok()?;
        if gti.hwndCaret.0.is_null() {
            return None;
        }
        let rc = gti.rcCaret;
        if rc.bottom - rc.top <= 0 {
            return None;
        }
        let mut tl = POINT { x: rc.left, y: rc.top };
        let mut br = POINT { x: rc.right, y: rc.bottom };
        let h: HWND = gti.hwndCaret;
        let _ = ClientToScreen(h, &mut tl);
        let _ = ClientToScreen(h, &mut br);
        if tl.x == 0 && tl.y == 0 {
            return None;
        }
        Some(RECT { left: tl.x, top: tl.y, right: br.x, bottom: br.y })
    }
}

fn process_name(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(h);
        if !ok {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().unwrap_or("").to_lowercase()
    }
}

fn last_chars(s: &str, n: usize) -> String {
    let count = s.chars().count();
    s.chars().skip(count.saturating_sub(n)).collect()
}

#[allow(dead_code)]
fn _assert_interface<T: Interface>() {}
