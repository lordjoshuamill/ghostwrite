# Ghostwrite (placeholder name)

AI autocomplete that works in any text field on Windows, powered by a local model through Ollama. Grey "ghost" text appears after your caret as you type. Press Tab to take the next word.

**Status:** the Windows exe builds cleanly and the text logic passes its tests, but it has not yet been run on a real Windows PC (it was built on Linux, and Wine would not start there). Expect some per-app tuning on first runs.

"Ghostwrite" is a working name only. It is an original app written from scratch. No code, binaries, assets or branding from Cotypist are used.

## 1. How Cotypist works (from public sources)

Cotypist is a macOS app by Accelerated Thought GmbH (Daniel Gräfe, who also made Timing).

| Piece | What Cotypist does | Likely macOS mechanism |
|---|---|---|
| Reading text | Reads the field you are typing in, in almost any app | Accessibility API (AXUIElement: focused element, AXValue, AXSelectedTextRange) |
| Extra context | Optional: nearby on-screen text, clipboard | Screen Recording plus on-device OCR (Vision); NSPasteboard |
| Showing suggestions | Inline grey text after the caret; a "mirror window" in apps like Firefox where it can't find the caret | Borderless overlay window placed using AXBoundsForRange |
| Accepting | Tab = next word, key above Tab = whole suggestion, Ctrl + key above Tab = suggest now, Esc = dismiss, Option+Tab = real Tab | Event tap (CGEventTap) that swallows those keys only while a suggestion shows |
| Inserting | Types the accepted text into the app; may use the clipboard briefly for long text | Synthetic key events or AX value writes; paste for long text |
| Model | Local, offline. Reported to be Qwen 2.5 1.5B. Needs 100 to 200 ms per suggestion | Probably llama.cpp or MLX on Apple Silicon. About 1 to 2.5 GB RAM |
| Privacy | Skips password fields and password managers. Optional encrypted "personalization" recording | AXSecureTextField, app deny list |
| Per-app | On/off per app, compatibility mode, off by default in code editors, special support for terminals with AI agents | Bundle ID rules |
| Price | 30-day Pro trial, then free tier (about 100 words a day), Plus and Pro subscriptions | |
| Platforms | Apple Silicon, macOS 14+. No Windows version (they have a waitlist) | |

Sources: cotypist.app (home page, help/privacy, help/troubleshooting) and implicator.ai's write-up on Cotypist.

## 2. Mapping to Windows

| macOS piece | Windows equivalent used here | Limits |
|---|---|---|
| Accessibility API | **UI Automation** (IUIAutomation, TextPattern2.GetCaretRange, TextPattern, ValuePattern) | Apps with poor UIA support (some Electron apps, games, remote desktop) give no text. Chrome and Edge expose UIA once a client asks |
| Caret position | **GetGUIThreadInfo** (system caret, kept by Notepad, Office, Chromium), then UIA text range bounds | Some apps never report a caret. We fall back to a box under the field |
| Event tap | **Low-level keyboard hook** (WH_KEYBOARD_LL) plus a mouse hook to dismiss on click | Cannot see keys sent to elevated (admin) apps unless Ghostwrite also runs as admin |
| Overlay window | Topmost, click-through, no-activate popup window drawn with GDI. Background colour is sampled from the screen so it blends in | Covers text to the right of the caret when typing mid-line. Not real inline text |
| Synthetic typing | **SendInput** with KEYEVENTF_UNICODE | A few apps ignore Unicode injection |
| Password skip | UIA IsPassword plus a process deny list | |
| Local model | **Ollama** HTTP API, raw prompt continuation | First request loads the model (a few seconds) |

A future, more native option is a **Text Services Framework (TSF)** text service (how IMEs work). It gets exact caret and text from the app and could draw true inline text, but it is much more work, needs installing as a system component, and behaves differently per app. Worth trying after the MVP proves the idea.

## 3. Plan

**Architecture**

```
keyboard/mouse hooks ──► main thread (message loop, overlay, tray)
                              │  debounce 180 ms
                              ▼
                        worker thread
                        ├─ UI Automation: focused field, text before caret, caret rect
                        ├─ skip: password, read-only, excluded apps, too little text
                        ├─ reuse last suggestion if you typed along with it
                        └─ Ollama /api/generate (raw, stop at newline, ≤ 8 words)
                              │
                              ▼
                        overlay shows grey text at caret
Tab ► types next word (SendInput) ► worker re-shows the rest at the new caret, no model call
```

**Tech stack**: Rust with the `windows` crate, and egui for the app window. One small .exe (about 5 MB), no runtime to install, fast hooks. Cross-compiles from Linux, so it can be built anywhere.

**Model**: `qwen2.5:0.5b-base` through Ollama by default. Base (non-chat) models continue your text; chat models tend to answer it, which reads as off topic. The prompt starts with one line naming the app and window (e.g. Outlook, "Re: Invoice") so the model writes the right kind of text, and suggestions that are punctuation only, chat scaffolding, loops or echoes of what you just typed are dropped (ideas from the open-source Cotabby and KeyType projects, reimplemented here). Earlier default was `qwen2.5:1.5b` (Qwen is open-source, from Alibaba; no Meta/Llama). Swap in any Ollama model in settings. Good alternatives: `qwen2.5:0.5b` (faster, for laptops without a GPU), `qwen2.5:3b` (better, slower), `gemma3:1b`, `phi4-mini`. Base (non-chat) models usually continue text more naturally than chat models.

**MVP scope (built)**
- Suggestions in any app with UI Automation text support
- Tab = next word, key above Tab (` on US layouts) = whole suggestion, Esc = dismiss, Ctrl + key above Tab = suggest now
- Keeps the rest of a suggestion while you type along with it, without a new model call
- Skips password fields, read-only fields, and a deny list (password managers, terminals, remote desktop)
- Tray icon: turn on/off, open settings, quit
- JSON settings: model, Ollama URL, debounce, word limit, context size, deny list, font
- High-DPI aware

**Next steps (not built)**
1. Test on real Windows apps and tune caret placement per app (Chrome, Edge, Word, Outlook, Slack, Notepad, Teams)
2. Per-app on/off from the tray, and a settings window
3. Streaming tokens and cancelling stale requests to cut latency
4. Bundle a model runtime (llama.cpp) so Ollama isn't needed
5. Better drawing: per-pixel alpha so text behind isn't covered; match the app's font
6. Optional personalization from your own writing, stored encrypted on the PC
7. Installer, autostart, code signing (unsigned exes trigger SmartScreen)

**Risks**
- App coverage: UIA quality varies a lot. Electron apps and Google Docs may need workarounds (Google Docs needs its screen reader mode)
- Latency: on a CPU-only PC a 1.5B model can take 300 to 800 ms. The 0.5B model helps
- Antivirus: global keyboard hooks plus SendInput look like a keylogger to some security tools. Signing and clear docs help
- Admin apps: a normal-level app can't hook or type into apps running as admin
- Shortcut clashes: Ctrl+` is VS Code's terminal toggle; Tab is swallowed only while a suggestion shows

## 4. Run it on Windows

1. Download **Ghostwrite.exe** (from the latest "Build for Windows" run on GitHub, under Actions, or from the project folder) and double-click it. Windows SmartScreen may warn because the exe is unsigned: choose "More info" then "Run anyway".
2. In the install window, choose whether you want a desktop icon and to start with Windows, then click **Install Ghostwrite**. It copies itself to `%LOCALAPPDATA%\Ghostwrite`, adds desktop and Start menu shortcuts, and appears in Windows Settings > Apps.
3. Open Ghostwrite. If Ollama is missing, the Home page has a **Get Ollama** button; once Ollama runs, a **Download** button gets the model.

To update, download the new Ghostwrite.exe and double-click it: the same window says **Update Ghostwrite**. To uninstall, use Windows Settings > Apps > Ghostwrite, or General > Uninstall in the app.

**The app window:** opens on first run, and whenever you click the tray icon or run ghostwrite.exe again. It has:
- **Home:** on/off switch, checks that Ghostwrite, Ollama and the model are ready (with a Download button), words completed, and a box to try suggestions
- **You:** a short note about you that every suggestion gets, notes for single apps (like "Reply in English" for WhatsApp), and learning: when turned on, it keeps sentences you finish, encrypted with your Windows account, and shows the model a few similar ones. "Forget what it learned" deletes them.
- **Apps:** turn Ghostwrite off in chosen apps (pick from open apps or type a name)
- **Model:** pick a downloaded model, download recommended Qwen models with progress, and tune wait time, suggestion length and creativity
- **Shortcuts:** the keys
- **General:** start with Windows, open the log and settings files, privacy note

![Ghostwrite home screen](docs/app-home.png)

**Using it:** open Notepad, type a sentence, then pause. Grey text appears after the caret.
- **Tab**: accept the next word
- **` (key above Tab)**: accept the whole suggestion
- **Esc**: dismiss
- **Ctrl + `**: ask for a suggestion now

Settings: tray icon, "Open settings file". Restart Ghostwrite after editing. File: `%APPDATA%\Ghostwrite\config.json`. Errors are logged to `ghostwrite.log` in the same folder (typed text is never logged).

### If no suggestions appear

1. Check the tray (click ^ near the clock) for the Ghostwrite icon. If it's missing, open Ghostwrite from the desktop or Start menu.
2. Right-click the icon and choose **Open log file**. Each pause in typing adds a line that says why a suggestion did or didn't appear (it never records what you typed). Common lines:
   - "did not answer ... Is Ollama running": open Ollama from the Start menu, or run `ollama pull qwen2.5:1.5b`
   - "not a text field: control type ...": that app doesn't expose its text to Windows; send the line so support can be added
   - "on the excluded list": remove the app from `excluded_apps` in settings

### Build from source

On Windows (with Rust installed from rustup.rs):
```
cargo build --release --target x86_64-pc-windows-msvc
```
Remove `.cargo/config.toml` first, or keep it and install the GNU toolchain. The exe lands in `target\...\release\ghostwrite.exe`. Run it with `--background` to skip the install window while developing.

On Linux (what was used here):
```
sudo apt install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build --release     # .cargo/config.toml selects the Windows target
```

Unit tests for the text logic run anywhere:
```
rustc --edition 2021 --test src/text.rs -o text_tests && ./text_tests
```

## 5. Files

- `src/main.rs`: hooks, overlay window, tray, accept logic, worker loop
- `src/uia.rs`: UI Automation reads, caret position, password and read-only checks
- `src/llm.rs`: Ollama client
- `src/text.rs`: the prompt, suggestion clean-up, next-word split, reuse while typing along (with tests)
- `src/spell.rs`: autocorrect with the spell checker built into Windows (ISpellChecker); `text::finished_word` and `text::pick_correction` decide what is safe to fix
- `src/learn.rs`: which finished sentences learning keeps and which ones fit what you're typing (with tests)
- `src/memory.rs`: saves learned sentences encrypted with Windows DPAPI
- `src/config.rs`: settings, word stats and log file
- `src/settings_ui.rs`: the app window (egui), run as `ghostwrite.exe --settings`
- `src/ui_kit.rs`: the app's look: Inter typeface, light and dark colours that follow Windows, grouped panels, switches, buttons and sidebar icons
- `src/system.rs`: start with Windows, finding the running app, app list
- `src/install.rs`: install, update and uninstall (shortcuts, Settings > Apps entry)
- `assets/`: the app icon, and the Inter typeface (SIL Open Font License, in `assets/fonts/OFL.txt`)
- `.github/workflows/build.yml`: builds, tests and smoke-runs the exe on a Windows machine for every push
