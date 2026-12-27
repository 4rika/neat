# Neat

Lightweight Windows tray app for live English + Indonesian typing suggestions and selection-based AI writing polish, built with **Tauri v2**, **Rust**, and **React/TypeScript**.

## Features

- **Live 3-word suggestions & prefix autocomplete (0ms offline)** — Uses a compact 134k+ English word list (derived from [Harper's](https://github.com/Automattic/harper) Apache-2.0 dictionary, zero heavy AST overhead), a KBBI-filtered Indonesian dictionary (~10k words), and casual chat skip rules.
- **Offline grammar catches** — Instant `a`/`an` vowel-sound correction (`a email` → `an email`) and duplicate-word cleanup (`the the` → `the`).
- **Auto-Fix toggle (default OFF)** — Automatically fixes confident typos on Space/punctuation; press `Backspace` right after to revert.
- **Local learning & Custom Dictionary** — Passively learns personal vocabulary and word pairs (stored locally in `%APPDATA%\Neat\learned.json`), plus an editable `custom_words.txt` (`word` to allow, `typo=fix` to replace). Optional **AI Learn** classifies unknown words from sentences in the background using your own Gemini key.
- **`Ctrl + A` / `Alt + Q` AI Popup** — Select all (`Ctrl + A`) or highlight any sentence (`Alt + Q`) to open a non-intrusive card with:
  - **Fix** — Full grammar & typo fix + 1-line learning note showing what changed
  - **Natural** — Fluent, smooth rewrite
  - **Shorten** — Tighter, more direct version
  - **Ask AI** — Any custom instruction (translate, summarize, change tone, etc.)
  - Never auto-replaces: preview first, click **Apply**, and **Undo** anytime.
- **Low RAM & native feel** — Warm click-through `WS_EX_NOACTIVATE` overlay (hidden from Alt+Tab, auto-dismisses on outside click or app switch) + lazy-destroy Settings window.
- **Privacy** — Zero telemetry. Bring your own free Google Gemini API key (stored locally in `%APPDATA%\Neat\config.json`). Password managers, Explorer, and terminals are skipped automatically.

## Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `→` / `←` | Cycle between the 3 live suggestions |
| `Tab` | Insert highlighted suggestion (+ space) |
| `Space` *(after `→`/`←`)* | Insert highlighted suggestion (+ space) |
| `Alt + 1 / 2 / 3` | Directly insert suggestion #1, #2, or #3 |
| `Backspace` *(after Auto-Fix)* | Revert last auto-fix |
| `Ctrl + A` | Open AI popup for the whole text box |
| `Alt + Q` | Open AI popup for highlighted text |
| `Esc` | Dismiss popup |

## Development

```bash
npm install
npm run tauri:dev
```

Run dictionary unit tests:

```bash
cd src-tauri && cargo test
```

## Build NSIS Installer

```bash
npm run build:nsis
```

## License

MIT — see [LICENSE](LICENSE).
