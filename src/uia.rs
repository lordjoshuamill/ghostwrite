//! Reads the focused text field through Windows UI Automation (the Windows
//! counterpart of the macOS Accessibility API) and finds where the caret is.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use windows::core::{Interface, BSTR, VARIANT};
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
    /// Title of the window being typed in (e.g. an email subject), for context.
    pub window_title: String,
}

/// Title of the foreground window.
pub fn foreground_title() -> String {
    unsafe {
        let h = GetForegroundWindow();
        let mut buf = [0u16; 512];
        let n = windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(h, &mut buf);
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
}

pub enum Skip {
    NoFocus,
    Password,
    /// Why the focused element was not treated as a text field (no typed text in here).
    NotEditable(String),
}

impl std::fmt::Display for Skip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Skip::NoFocus => write!(f, "no focused element"),
            Skip::Password => write!(f, "password field"),
            Skip::NotEditable(why) => write!(f, "{why}"),
        }
    }
}

pub struct Reader {
    uia: IUIAutomation,
    /// A text box found inside a frame (like WhatsApp's web view) that Windows
    /// reported as focused, kept with that frame so the next read is quick.
    inner: RefCell<Option<(IUIAutomationElement, IUIAutomationElement)>>,
    /// A frame searched a moment ago with no text box focused inside it.
    empty: RefCell<Option<(IUIAutomationElement, Instant)>>,
}

/// How long a frame with nothing focused inside is left alone before it is
/// searched again, so typing in an app with no text box stays cheap.
const EMPTY_FRAME_WAIT: Duration = Duration::from_secs(4);

impl Reader {
    pub fn new() -> windows::core::Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            Ok(Reader { uia, inner: RefCell::new(None), empty: RefCell::new(None) })
        }
    }

    pub fn read(&self, max_chars: i32) -> Result<FieldInfo, Skip> {
        unsafe {
            let el = self.uia.GetFocusedElement().map_err(|_| Skip::NoFocus)?;
            let pid = el.CurrentProcessId().unwrap_or(0) as u32;
            let process = process_name(pid);
            let ctype = el.CurrentControlType().unwrap_or_default();
            match examine(&el, &process, max_chars) {
                Err(Skip::NotEditable(why)) if is_frame(ctype) => {
                    // Web views (WhatsApp, Teams, new Outlook) can report only
                    // their outer frame as focused. Look inside it for the box
                    // that really has the keyboard.
                    match self.focused_inside(&el) {
                        Some(inner) => examine(&inner, &process, max_chars).map_err(|e| match e {
                            Skip::NotEditable(w) => Skip::NotEditable(format!("{w} (inside {why})")),
                            other => other,
                        }),
                        None => Err(Skip::NotEditable(format!("{why}, and nothing inside it has the keyboard"))),
                    }
                }
                other => other,
            }
        }
    }

    /// The element that has the keyboard, looking inside web view frames.
    unsafe fn focused_field(&self) -> Option<IUIAutomationElement> {
        let el = self.uia.GetFocusedElement().ok()?;
        let ctype = el.CurrentControlType().unwrap_or_default();
        if is_frame(ctype) && el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).is_err() {
            if let Some(inner) = self.focused_inside(&el) {
                return Some(inner);
            }
        }
        Some(el)
    }

    /// The text selected in the focused field, if any (up to `max_chars`).
    pub fn selection(&self, max_chars: i32) -> Option<String> {
        unsafe {
            let el = self.focused_field()?;
            if el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false) {
                return None;
            }
            let tp = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
            let sel = tp.GetSelection().ok()?;
            if sel.Length().ok()? < 1 {
                return None;
            }
            let r = sel.GetElement(0).ok()?;
            let t = r.GetText(max_chars).ok()?.to_string();
            if t.trim().is_empty() {
                None
            } else {
                Some(t)
            }
        }
    }

    /// The text shown in the front window, newest last, for a reply starter:
    /// the names of its text pieces (chat bubbles are usually these), up to
    /// `max_chars` from the end. Never includes the box being typed in.
    pub fn conversation(&self, max_chars: usize) -> Option<String> {
        unsafe {
            let hwnd = GetForegroundWindow();
            let root = self.uia.ElementFromHandle(hwnd).ok()?;
            let cond = self
                .uia
                .CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_TextControlTypeId.0))
                .ok()?;
            let started = Instant::now();
            let all = root.FindAll(TreeScope_Descendants, &cond).ok()?;
            let n = all.Length().unwrap_or(0);
            let mut pieces: Vec<String> = Vec::new();
            let mut total = 0usize;
            // From the bottom up, so the newest messages are kept.
            for i in (0..n).rev() {
                let Ok(e) = all.GetElement(i) else { continue };
                let name = e.CurrentName().map(|b| b.to_string()).unwrap_or_default();
                let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
                if name.chars().count() < 2 || pieces.last() == Some(&name) {
                    continue;
                }
                total += name.chars().count() + 1;
                pieces.push(name);
                if total >= max_chars || pieces.len() >= 40 {
                    break;
                }
            }
            let ms = started.elapsed().as_millis();
            if ms > 400 {
                crate::config::log(&format!("reading the conversation took {ms} ms"));
            }
            pieces.reverse();
            let text = pieces.join("\n");
            let text: String = text.chars().rev().take(max_chars).collect::<Vec<_>>().into_iter().rev().collect();
            if text.trim().is_empty() {
                None
            } else {
                Some(text)
            }
        }
    }

    /// The element inside `frame` that has the keyboard, if any.
    unsafe fn focused_inside(&self, frame: &IUIAutomationElement) -> Option<IUIAutomationElement> {
        // The box found last time in this same frame, if it still has the keyboard.
        if let Some((f, inner)) = self.inner.borrow().as_ref() {
            if self.same(f, frame) && inner.CurrentHasKeyboardFocus().map(|b| b.as_bool()).unwrap_or(false) {
                return Some(inner.clone());
            }
        }
        if let Some((f, at)) = self.empty.borrow().as_ref() {
            if at.elapsed() < EMPTY_FRAME_WAIT && self.same(f, frame) {
                return None;
            }
        }
        let started = Instant::now();
        let found = self
            .uia
            .CreatePropertyCondition(UIA_HasKeyboardFocusPropertyId, &VARIANT::from(true))
            .ok()
            .and_then(|cond| frame.FindFirst(TreeScope_Descendants, &cond).ok())
            .filter(|f| !self.same(f, frame));
        let ms = started.elapsed().as_millis();
        if ms > 250 {
            crate::config::log(&format!("looking inside a frame for the text box took {ms} ms"));
        }
        match found {
            Some(inner) => {
                *self.inner.borrow_mut() = Some((frame.clone(), inner.clone()));
                *self.empty.borrow_mut() = None;
                Some(inner)
            }
            None => {
                *self.empty.borrow_mut() = Some((frame.clone(), Instant::now()));
                None
            }
        }
    }

    unsafe fn same(&self, a: &IUIAutomationElement, b: &IUIAutomationElement) -> bool {
        self.uia.CompareElements(a, b).map(|r| r.as_bool()).unwrap_or(false)
    }
}

/// Containers that can hold a web page or web app, where the real text box
/// may sit further in than the element Windows says is focused.
fn is_frame(ctype: UIA_CONTROLTYPE_ID) -> bool {
    ctype == UIA_PaneControlTypeId || ctype == UIA_CustomControlTypeId
}

/// Reads one element as a text field, or says why it isn't one.
unsafe fn examine(el: &IUIAutomationElement, process: &str, max_chars: i32) -> Result<FieldInfo, Skip> {
    if el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false) {
        return Err(Skip::Password);
    }
    let ctype = el.CurrentControlType().unwrap_or_default();
    let what = format!("control type {} in {}", ctype.0, if process.is_empty() { "?" } else { process });

    let value: Option<IUIAutomationValuePattern> = el.GetCurrentPatternAs(UIA_ValuePatternId).ok();
    let read_only = value
        .as_ref()
        .and_then(|v| v.CurrentIsReadOnly().ok())
        .map(|b| b.as_bool())
        .unwrap_or(false);
    if read_only {
        return Err(Skip::NotEditable(format!("read-only {what}")));
    }

    // A text range at the caret (TextPattern2), else the selection (TextPattern).
    let (caret_range, caret_active) = match caret_range(el) {
        Some((r, a)) => (Some(r), a),
        None => (None, false),
    };
    let has_sys_caret = system_caret().is_some();
    // Edit boxes always count. Rich editors (Windows 11 Notepad, Word, browsers'
    // rich text areas) often report Document or Custom: they count when they
    // say their caret is live, or Windows shows a text caret. Search boxes on
    // web pages and browser address bars report ComboBox: they count when you
    // can type in them (an editable value with text in reach).
    let editable = ctype == UIA_EditControlTypeId
        || caret_active
        || (ctype == UIA_DocumentControlTypeId && (value.is_some() || has_sys_caret))
        || (ctype == UIA_ComboBoxControlTypeId && value.is_some() && (caret_range.is_some() || has_sys_caret));
    if !editable {
        return Err(Skip::NotEditable(format!(
            "not a text field: {what}, text range {}, caret active {caret_active}, system caret {has_sys_caret}",
            caret_range.is_some()
        )));
    }

    let before = match &caret_range {
        Some(r) => text_before(r, max_chars),
        None => None,
    }
    .or_else(|| {
        let v = value.as_ref()?.CurrentValue().ok()?.to_string();
        Some(last_chars(&v, max_chars as usize))
    })
    .ok_or_else(|| Skip::NotEditable(format!("could not read text from {what}")))?;

    let anchor = if let Some(r) = system_caret() {
        Anchor::Caret(r)
    } else if let Some(r) = caret_range.as_ref().and_then(|r| caret_rect_from_range(r)) {
        Anchor::Caret(r)
    } else {
        let b = el.CurrentBoundingRectangle().unwrap_or_default();
        Anchor::Below(b)
    };

    Ok(FieldInfo { before, anchor, process: process.to_string(), window_title: foreground_title() })
}

/// Returns the caret range and whether the app says the caret is live there.
unsafe fn caret_range(el: &IUIAutomationElement) -> Option<(IUIAutomationTextRange, bool)> {
    if let Ok(tp2) = el.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) {
        let mut active = BOOL(0);
        if let Ok(r) = tp2.GetCaretRange(&mut active) {
            return Some((r, active.as_bool()));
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
    Some((r, false))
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

pub fn process_name(pid: u32) -> String {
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
