# Aethr Flow

Offline dictation for Windows. Hold a key, speak, and cleaned-up text appears
where your cursor is. No account, no upload, no subscription during beta.

**Status: 0.1.12-beta.** Record → recognise → clean → inject works end to end.
Caps Lock is the only trigger: hold for push-to-talk, double-tap for hands-free,
tap to end. `Ctrl+Alt+V` pastes your newest dictation again in any app. The
Windows built-in recogniser keeps the app usable with zero downloads, Whisper
Base is the recommended default model, and every model download is hash-pinned.
Profiles and per-app overrides reach the pipeline.

---

## Run it

The Windows beta is available as source. There is no prebuilt installer in
GitHub Releases yet. To build it on Windows 10 or 11, install Node.js 22 LTS,
Git, and the [Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/#windows)
including the Microsoft C++ desktop build tools, WebView2, and stable Rust.

```powershell
git clone https://github.com/AryanSingh2k4/aethrflow.git
cd aethrflow
npm ci
npm run bundle
```

Find the generated installers under `src-tauri/target/release/bundle/` in
the `nsis` and `msi` folders. Local builds are unsigned. To run the app
directly from the same checkout, use `npm run app`.

### Development

```bash
npm ci
npm run dev          # UI only, in a browser — fastest loop
npm run app          # full Tauri app
npm run build        # type-check + production bundle
cargo test --workspace
```

Preview a window in the browser:

| URL | Window |
|---|---|
| `http://localhost:1420/?w=overlay` | the voice bar (click it) |
| `http://localhost:1420/?w=onboarding` | first-run flow |
| `http://localhost:1420` | settings |

---

## How a sentence travels

```
hotkey ──▶ cpal capture ──▶ energy VAD trim ──▶ recogniser
       ──▶ rules engine (<1 ms) ──▶ password guard ──▶ SendInput / paste
       ──▶ history.json
```

| Stage | Crate / file | State |
|---|---|---|
| **Capture** — device enumeration, N-channel downmix, resample to 16 kHz, 60 s cap, release tail | `crates/aethr-audio` | done, 24 tests |
| **VAD** — DC-removed adaptive noise floor, 12 dB margin, full-utterance trim keeping internal pauses, 120/250 ms padding | `crates/aethr-audio` | done (energy-based; Silero in 0.2.0) |
| **Recognition** — three engines behind one trait | `crates/aethr-asr` | done, 21 tests |
| ↳ **default once installed:** Whisper via `whisper-cli.exe` | `crates/aethr-asr` + `crates/aethr-models` | one click in Settings → Models |
| ↳ fallback: Windows Speech Recognition | `src-tauri/src/pipeline.rs` | works with zero downloads, rough accuracy |
| ↳ any other `whisper-cli`-style binary | `crates/aethr-asr` `SidecarAsr` | configurable |
| ↳ later: Parakeet TDT 0.6B v2 in-process | sherpa-onnx | not yet |
| **Cleanup** — fillers, stutters, retractions, numbers, spoken punctuation, code conventions, dictionary | `crates/aethr-rules` | done, 130 eval cases |
| **Diff guard** — rejects any LLM rewrite that invents, reorders or deletes unretracted words | `crates/aethr-diffguard` | done, 28 tests |
| **Tier 1 cleanup** — optional local LLM sidecar, always gated by the diff guard | `crates/aethr-clean` | done, 23 tests · off by default |
| **Licence** — Ed25519 signed files, no activation server, no phone-home | `crates/aethr-licence` | done, 42 tests · unenforced in beta |
| **Hotkeys** — Caps Lock only: hold = push-to-talk, double-tap = hands-free, tap = end; the key is swallowed so caps state never flips. Global `Ctrl+Alt+V` re-pastes the newest take | `src-tauri/src/hotkeys.rs`, `platform/hotkey.rs` | done |
| **Injection** — unicode `SendInput`, chunked for long text; clipboard-paste fallback with restore; UIA password-field guard | `src-tauri/src/platform` | done |
| **Model downloads** — resumable, SHA-256 verified against pinned upstream hashes | `crates/aethr-models` | done, 18 tests |
| **Runtime** — session machine, profile resolution, history, retention | `crates/aethr-core` | done, 56 tests |

**Which recogniser am I using?** Settings → Models. If Whisper is installed it
is used; otherwise Aethr falls back to the Windows engine, warns you in that
pane, and offers the one-click install.

---

## Layout

```
src/                     React UI (Tauri webview)
  components/ui/         button, switch, chip, keycap, toast…
  components/brand/      wordmark + mark
  windows/overlay/       the voice bar
  windows/settings/      rail + 10 panes
  windows/onboarding/    first run
  lib/                   typed bridge to Rust, mock data, formatting
crates/aethr-rules/      deterministic text cleanup
crates/aethr-core/       sessions, profiles, history, settings
crates/aethr-audio/      capture, resampling, VAD
crates/aethr-asr/        recognition adapters + WAV I/O
crates/aethr-models/     resumable verified downloads
crates/aethr-diffguard/  LLM output safety net
crates/aethr-clean/      optional Tier 1 cleanup sidecar
crates/aethr-licence/    offline signed licences
src-tauri/               windows, tray, hotkeys, injection, pipeline
docs/                    enterprise deployment notes
```

---

## Design

Warm paper and ink, edited like a page rather than a dashboard. EB Garamond is
reserved for the Home greeting; Hanken Grotesk carries the interface and every
transcript. One deep oxblood for depth and selection, apricot for words the
engine changed, tomato only when the microphone is live. Flat colour — no
gradients, glass or glow. The older design notes are in `DESIGN.md`.

## Privacy

Nothing leaves the machine. The only code that can open a socket is
`crates/aethr-models`, and it runs only when you press Download. History,
settings, vocabulary and snippets live in `%APPDATA%\Aethr Flow\`.

## What's new in 0.1.12

- **Full-sentence trimming.** A pause in the middle of a dictation no longer
  ends the clip: "Hello. [pause] My name is Aryan Singh." is sent to Whisper
  whole instead of being cut to "Hello."
- **Release tail.** Capture holds on for 180 ms after key-up so the last
  syllable is not clipped by the release or the device buffer.
- **Steadier VAD.** DC-removed frame energy, a Hex-style adaptive noise floor
  with a 12 dB margin, and whole-clip floor estimation for speech that starts
  at the first sample.
- Retains 0.1.11's **Paste last (`Ctrl+Alt+V`)**, History reading pane,
  Profiles **Try it**, and **Ctrl+K** settings search.

## Known limits (0.1.12)

- Microphone capture depends on Windows microphone permission; if the OS blocks
  access, Aethr records silence and says so.
- Energy VAD, not Silero — a long continuous tone can be mistaken for room noise.
- Clipboard-paste injection restores text only; images/files on the clipboard are lost.
- UIA password detection is best-effort with a 120 ms budget; it fails open.
- Parakeet is not wired yet and is not available without a pinned hosted export.
  Whisper Base is the recommended engine; the Windows engine is a zero-download fallback.
- Tier 1 cleanup needs a sidecar binary in `clean.json`; no model ships with it.
- Licences are generated and verified but nothing enforces them in beta.
- The installer is unsigned, so Windows SmartScreen will warn on first run.
- There is no auto-update. Model downloads are the only network use.

**259 tests** in the library crates and **25** in the Tauri shell, **130** of them
eval cases against the rules engine.

---

Aethr Flow is an independent product. Not affiliated with Wispr Flow or Microsoft.
