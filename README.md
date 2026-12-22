<p align="center">
  <img src="assets/icon-256.png" width="96" alt="Ghostwrite logo, a white pixel ghost">
</p>

<h1 align="center">Ghostwrite</h1>

<p align="center">
  AI suggestions as you type, in almost any app on Windows.<br>
  The model runs on your own PC through Ollama, so nothing you type leaves it.
</p>

<p align="center">
  <a href="https://github.com/lordjoshuamill/ghostwrite/releases/latest"><b>Download the latest build</b></a>
</p>

![Grey suggestion text after the caret, with a small tab key](docs/hero.png)

## What it does

- **Suggests as you type:** pause for a moment and grey text appears after your caret. Tab takes the next word (or 2 or 3, your choice), Ctrl + Right arrow takes one word, the key above Tab takes it all, Esc hides it.
- **Fixes typos:** finish a word and a clear typo is corrected, in British or American English if you pick one. Backspace straight after puts your word back.
- **Rewrites:** select text (or stop at the end of a sentence), press Ctrl + Shift + Space, and a cleaner version appears in a bubble to take or skip.
- **Reply starters:** press Ctrl + ` in an empty chat box and Ghostwrite drafts an opening line from the messages on screen.
- **Emoji shortcuts:** :fire: and a space becomes 🔥.
- **Stays out of your way:** pause for an hour or turn it off in one app from the tray, and it goes quiet by itself in an app where you keep skipping its suggestions.
- **Your own keys:** pick the keys that take a word, take everything, suggest now and rewrite.
- **Sounds like you:** an optional note about you, notes for single apps, and opt-in learning that stays encrypted on your PC.
- **A model library in the app:** hand-picked small open models and a search of Hugging Face, with pause, resume and cancel for downloads.
- **Private:** no account, no cloud, no tracking. Password boxes are skipped.
- **Updates itself:** Ghostwrite looks for a new build every few hours from the tray and shows a Windows notification once per build. Click it (or Install update in the tray menu) and it downloads, checks and installs the build. One click in the app does the same.

## The app

| | |
|---|---|
| ![Home, dark](docs/home-dark.png) | ![Model library, dark](docs/model-library.png) |
| **Home:** where things stand, words completed and a place to try it | **Model:** the model in use, the library and how suggestions behave |
| ![Welcome walkthrough](docs/welcome.png) | ![General settings, light](docs/general-light.png) |
| **Welcome:** a short walkthrough on first open | **General:** appearance, start with Windows, typos and updates |

Light and dark follow Windows, or you can pick one in General.

## Get started

1. Download **Ghostwrite.zip** from the [latest release](https://github.com/lordjoshuamill/ghostwrite/releases/latest), open it and double-click **Ghostwrite.exe**. Windows may warn because the exe isn't signed yet: choose "More info", then "Run anyway".
2. Click **Install Ghostwrite**. The welcome walkthrough then helps you get [Ollama](https://ollama.com/download) and the writing model.
3. Open Notepad, type a sentence and pause.

"Ghostwrite" is a working name. It's an original app written from scratch, with no code, binaries, assets or branding from Cotypist.

---

The rest of this page is the research and the plan the app was built from.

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
Tab ► types the next word(s) (SendInput) ► worker re-shows the rest at the new caret, no model call
    (the rest is kept in memory, so quick extra Tabs keep taking words instead of reaching the app)
```

**Tech stack**: Rust with the `windows` crate, and egui for the app window. One small .exe (about 5 MB), no runtime to install, fast hooks. Cross-compiles from Linux, so it can be built anywhere.

**Model**: `qwen2.5:0.5b-base` through Ollama by default. Base (non-chat) models continue your text; chat models tend to answer it, which reads as off topic. The prompt starts with one line naming the app and window (e.g. Outlook, "Re: Invoice") so the model writes the right kind of text, and suggestions that are punctuation only, chat scaffolding, loops or echoes of what you just typed are dropped (ideas from the open-source Cotabby and KeyType projects, reimplemented here). Earlier default was `qwen2.5:1.5b` (Qwen is open-source, from Alibaba; no Meta/Llama). Swap in any Ollama model in settings. Good alternatives: `qwen2.5:0.5b` (faster, for laptops without a GPU), `qwen2.5:3b` (better, slower), `gemma3:1b`, `phi4-mini`. Base (non-chat) models usually continue text more naturally than chat models.

**MVP scope (built)**
- Suggestions in any app with UI Automation text support
- Tab = next word (1, 2 or 3 words per press, set in Shortcuts), Ctrl + Right arrow = one word, key above Tab (` on US layouts) = whole suggestion, Esc = dismiss, Ctrl + key above Tab = suggest now
- Tab presses right after taking words stay with Ghostwrite for a moment (1.5 s while words are left, 0.6 s after the last), and only in the window the suggestion was made for, so a burst of Tabs never moves focus or types into another app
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
- Shortcut clashes: Ctrl+` is VS Code's terminal toggle; Tab is swallowed only while a suggestion shows, or for a moment right after taking one

## 4. Run it on Windows

1. Download **Ghostwrite.exe** from the [latest release](https://github.com/lordjoshuamill/ghostwrite/releases/latest) and double-click it. Windows SmartScreen may warn because the exe is unsigned: choose "More info" then "Run anyway".
2. In the install window, choose whether you want a desktop icon and to start with Windows, then click **Install Ghostwrite**. It copies itself to `%LOCALAPPDATA%\Ghostwrite`, adds desktop and Start menu shortcuts, and appears in Windows Settings > Apps.
3. Open Ghostwrite. If Ollama is missing, the Home page has a **Get Ollama** button; once Ollama runs, a **Download** button gets the model.

To update, click the **Ghostwrite build N is ready** notification, choose **Install update** in the tray menu, or click **Update now** in the app (General > Updates checks too, and has the switch for the background check). Builds 29 and older can't update themselves, so download the new Ghostwrite.exe once and double-click it: the same window says **Update Ghostwrite**. To uninstall, use Windows Settings > Apps > Ghostwrite, or General > Uninstall in the app.

**The app window:** opens on first run, and whenever you click the tray icon or run ghostwrite.exe again. It has:
- **Welcome:** five short steps on first open: what Ghostwrite does, how to take a suggestion, getting Ollama and the model, a few choices, and a first try
- **Home:** on/off switch, checks that Ghostwrite, Ollama and the model are ready (with a Download button), words completed, and a box to try suggestions
- **You:** a short note about you that every suggestion gets, notes for single apps (like "Reply in English" for WhatsApp), and learning: when turned on, it keeps sentences you finish, encrypted with your Windows account, and shows the model a few similar ones. "Forget what it learned" deletes them.
- **Apps:** turn Ghostwrite off in chosen apps (pick from open apps or type a name)
- **Model:** pick or delete a downloaded model; a library of hand-picked open models and a Hugging Face search, with pause, resume and cancel; and wait time, suggestion length and creativity
- **Shortcuts:** pick your keys, how many words each press takes, and the typing extras (next suggestion right away, reply starters, going quiet, emoji)
- **General:** appearance, start with Windows, typo fixing and spelling, the welcome tour, updates, the log and settings files, privacy note


**Using it:** open Notepad, type a sentence, then pause. Grey text appears after the caret.
- **Tab**: accept the next word (or the next 2 or 3: Shortcuts > Words per Tab)
- **Ctrl + Right arrow**: accept one word
- **` (key above Tab)**: accept the whole suggestion
- **Esc**: dismiss
- **Ctrl + `**: ask for a suggestion now (in an empty chat box: a reply starter)
- **Ctrl + Shift + Space**: rewrite the selection, or the sentence before the caret
- **Esc, then Tab**: a normal Tab while grey text is showing

All of these except Ctrl + Right arrow and Esc can be changed in Shortcuts.

Settings: tray icon, "Open settings file". Restart Ghostwrite after editing. File: `%APPDATA%\Ghostwrite\config.json`. Errors are logged to `ghostwrite.log` in the same folder (typed text is never logged).

### If no suggestions appear

1. Check the tray (click ^ near the clock) for the Ghostwrite icon. If it's missing, open Ghostwrite from the desktop or Start menu.
2. Right-click the icon and choose **Open log file**. Each pause in typing adds a line that says why a suggestion did or didn't appear (it never records what you typed). Common lines:
   - "did not answer ... Is Ollama running": open Ollama from the Start menu, or run `ollama pull qwen2.5:1.5b`
   - "not a text field: control type ...": that app doesn't expose its text to Windows; send the line so support can be added
   - "on the excluded list": remove the app from `excluded_apps` in settings
   - "kept N extra accept key presses from reaching the app": you pressed Tab after the whole suggestion was taken; Ghostwrite held those presses back so they didn't move focus or type elsewhere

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
- `src/llm.rs`: Ollama client; reloads the model if Ollama stops answering
- `src/net.rs`: the https client (Windows' own secure connections) for updates and the library
- `src/library.rs`: the hand-picked models and the Hugging Face search
- `src/update.rs`: finds, downloads, checks and installs a new build
- `src/text.rs`: the prompt, suggestion clean-up, next-word split, reuse while typing along (with tests)
- `src/spell.rs`: autocorrect with the spell checker built into Windows (ISpellChecker); `text::finished_word` and `text::pick_correction` decide what is safe to fix
- `src/learn.rs`: which finished sentences learning keeps and which ones fit what you're typing (with tests)
- `src/memory.rs`: saves learned sentences encrypted with Windows DPAPI
- `src/config.rs`: settings, word stats and log file
- `src/settings_ui.rs`: the app window (egui), run as `ghostwrite.exe --settings`
- `src/ui_kit.rs`: the app's look: Inter typeface, light and dark colours, grouped panels, icon tiles, switches, sliders, text fields, pop-up menus and the pixel ghost logo
- `src/system.rs`: start with Windows, finding the running app, app list
- `src/install.rs`: install, update and uninstall (shortcuts, Settings > Apps entry)
- `assets/`: the app icon, and the Inter typeface (SIL Open Font License, in `assets/fonts/OFL.txt`)
- `docs/`: the pictures on this page
- `.github/workflows/build.yml`: builds, tests and smoke-runs the exe on a Windows machine for every push, checks every page and the welcome walkthrough draw, checks the updater downloads a real release and the library can search, and publishes a release for every change to main
