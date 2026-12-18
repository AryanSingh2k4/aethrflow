# Changelog

## 0.1.12 — full sentences, not just the first word

### Fixed

- **Dictation stopped at the first pause.** `speech_bounds` ended the clip at
  the first run of 300 ms of silence, so "Hello. [pause] My name is Aryan
  Singh." was trimmed to "Hello." and Whisper never saw the rest. Trimming now
  scans the whole take and keeps the span from the first speech frame to the
  **last**, preserving pauses inside the utterance. Only leading and trailing
  silence are removed.
- **The last syllable was clipped on key-up.** Capture now keeps the stream
  running for a short 180 ms release tail (capped at 600 ms), so the end of the
  final word is not lost to the release or the device buffer.
- **VAD calibration could learn speech as room tone.** The detector now follows
  Hex's pause-segmenter floor logic: DC-removed frame energy, adaptive floor
  that falls immediately and rises slowly, and a 12 dB speech margin. Speech
  that starts at sample zero is measured against the quietest frame in the
  clip, not a fixed opening window. Quiet-take fallback (peak below −48 dBFS)
  and the "never pass room tone to Whisper" guard are preserved.

### Tests

- Added regressions for speech–pause–speech bounds, speech at sample zero,
  steady noise rejection, and DC-offset microphones. Verified end to end by
  trimming a generated "Hello. [900 ms pause] My name is Aryan Singh." WAV
  with the real Rust trimmer and transcribing it with the bundled
  `whisper-cli.exe` (base and small models both returned the full sentence;
  the old trimmer returned only "Hello.").

## 0.1.11 — paste last, History reading pane, try-it output, Ctrl+K

Parity pass against Hex, plus a few things Hex does not have. Every shortcut
and control below is wired to the real pipeline.

### Added

- **Paste last dictation — `Ctrl+Alt+V`.** Re-types your newest dictation at
  the cursor without recording a new one or adding another History row. Also in
  the tray menu and documented in General. It keeps the fresh-take guardrails
  (password fields, elevated windows, clipboard fallback), is ignored while a
  take is recording, debounces key-repeat, and never runs two pastes at once.
  If another app already owns `Ctrl+Alt+V`, Aethr says so instead of silently
  doing nothing.
- **Paste again from History.** Any saved dictation can be typed into the
  active app from its detail pane, not only the newest one.
- **History is now a searchable list + reading pane.** Filter by profile,
  search raw or final text, move with ↑/↓ (or Ctrl+F to search), and read the
  final text next to what you actually said, each fix, duration, latency, word
  count and recogniser. Each new take stores its recogniser (older rows say
  “Not recorded”). Copy, pin, delete, and a direct link to retention settings
  live in the same view.
- **Output → Try it in Profiles.** Type a sentence and see the real rule
  pipeline for any profile: snippets expand, vocabulary and formatting rules
  run, and each fix is listed. Nothing is recorded or typed anywhere. A short
  strip explains what runs on every dictation.
- **Settings search — `Ctrl+K`.** A topbar Search button and `Ctrl+K` open a
  command palette for panes, settings rows and actions (theme toggle, copy data
  folder, open models folder). Enter jumps to the pane, scrolls the matching
  row into view and flashes it.
- **Home and History surface the `Ctrl+Alt+V` shortcut** where it is useful,
  and History links straight to the retention control.

### Changed

- Default settings window is 1080×720 (minimum 960×620) so the History split
  view has room; pane padding and heading spacing are tighter.
- Keycap and command-palette styles follow the existing warm dark/light tokens
  and never use gradients, glass or neon.

## 0.1.10 — one trigger, real state, no light flash

### Fixed

- **Caps Lock is the only trigger again.** The default mode is push-to-talk and
  onboarding plus General no longer offer Toggle, Right Ctrl or F8. Existing
  settings are normalised on launch, so “Delete everything” can no longer leave
  the app on a Ctrl+Shift+Space toggle.
- **“Delete everything” now resets custom profiles too**, and removes leftover
  markers and config files (`overlay-hidden`, `asr.json`, `clean.json`,
  `startup-error.txt`). Downloaded models are kept.
- **The overlay no longer blocks clicks.** Its native window matches the
  listening pill (156×36) and is click-through while transcribing, formatting,
  cleaning and done. Unreachable idle hover/keyboard controls are gone.
- **Theme “System” now persists**, resolves and follows OS theme changes in every
  window, including the overlay and the topbar toggle.
- **Onboarding mic rating placebo buttons are gone.** General's input meter now
  shows real microphone level during Test, and an empty microphone state is no
  longer hidden behind a fake default device.
- **Apps “Reset all overrides” works across sessions** via a new
  `clear_app_overrides` command and an `overridden` flag.
- **Elevated-window detection compares process token elevation**, so the UIPI
  warning actually fires. `open_url` is restricted to http/https/mailto, a
  restrictive CSP is in place, and the settings window and HTML boot dark to
  avoid a light flash.
- **The Whisper prompt is always seeded with “Aethr Flow”**, which reduces
  mangling of the product name in transcripts.

## 0.1.9 — everything the UI claimed now works

### Fixed

- **The app froze whenever you stopped dictating.** `start/stop/cancel_dictation`
  blocked Tauri's main thread for the whole ASR pass; they now run on a worker.
- **The built-in recogniser never produced text.** Its PowerShell loop threw at
  end-of-file and discarded every word. It now stops cleanly, and an existing
  stale script is replaced on launch.
- **A failed injection lost the transcript.** The text is now saved to History
  and copied to the clipboard before the error is shown.
- **Onboarding's mic test was a timer that always said “heard clearly”.** It now
  records for real, reports dBFS, and the chosen microphone is saved.
- **Profiles and per-app overrides were decorative.** Dictation now uses the
  saved profile, its toggles, and the app override.
- **“Delete everything” only deleted history.** It now clears vocabulary,
  snippets, overrides, known apps and settings too.
- **Launch at login and the sound cue were stored but never acted on.** Both are
  wired; the Run key follows the toggle.
- **Model checksums are pinned** (whisper.cpp v1.9.2, base/small/tiny). Models
  now installs the runtime plus base only; the unused Silero download is gone.
- **Models no longer freezes the window** while hashing installed files.
- **The idle pill is click-through**, and its native window shrinks as soon as
  the webview returns to idle.
- History entries can be pinned and deleted individually; pinned takes are kept
  past the retention window. Take ids no longer collide every 27.8 hours.
- The fake update check and the auto-learn / tone controls are gone, because
  neither was implemented. About shows the real version and only real credits.
- Theme changes now reach every window, including the overlay.

## 0.1.8 — standard window controls, and a real quit

### Changed

- **Window controls back where they belong:** minimise, maximise and close at the
  far right in the usual order. Close hides to the tray, which is what the tray
  menu expects.
- **New quit button** beside the theme toggle: it terminates the app and removes
  it from the notification area.

## 0.1.7 — Home, reworked

### Changed

- **Home centre rebuilt** to the reviewed mockup: the greeting is EB Garamond
  again with a softer second line, a one-step setup banner with progress rules
  and a single action, a large try-it card that holds the pill ("Click here, hold
  Caps Lock, and say something"), and the figures collapsed into one quiet line
  under a rule.
- **Completed setup steps are muted, not struck through** — a line through text
  means "removed from the transcript" here.

### Fixed

- **Every wave bar was invisible.** `--tomato` and `--apricot` were dropped when
  the palette was rewritten, so the pill's bars and its live dot painted
  transparent in both the overlay and the try-it card.

## 0.1.6 — new mark, close where you expect it

### Changed

- **New logo.** The mark is a cleaner loop-and-line; the lockup, mark and icon
  were replaced and the app/tray icons regenerated. Component aspect ratios are
  now read from each SVG's `viewBox`, so a future export needs no code change.
- **Close beside the theme toggle.** The top bar now reads
  `theme · close · minimised · maximise`; the duplicate close at the far right
  is gone.

## 0.1.5 — the bar listens, and you can touch it

### Changed

- **The waveform is real.** `aethr-audio` exposes the live peak from the capture
  callback; the pipeline emits it ~16×/s while recording, and the bars are drawn
  from that history. Silence is a flat line — no more decorative sine.
- **Smaller pill:** 44 px tall, 250–380 px wide, Garamond 17 px for the words.
- **Hover controls:** while listening, hovering swaps the key label for a stop
  button and a close button; when idle, a start button appears.
- The overlay window is now 360×84 — the pill's own rectangle — and no longer
  click-through, because hover controls need mouse events. It still never takes
  focus, so the caret stays where you were typing.

## 0.1.4 — oxblood, and a microphone you can actually check

### Fixed

- **Buttons were pink.** The dark-theme accent had been lightened to `#bf5566`
  for contrast. It is the brand oxblood again: `#862a37` (the documented dark
  value) with a `#9d3242` hover.
- **The microphone picker did nothing.** The pane listed devices but capture
  always opened the Windows default. Selection is now persisted as `micId` and
  passed to `Capture::with_device`; the device list comes from real WASAPI
  enumeration rather than a single hard-coded entry.
- **Quiet speech was thrown away.** A VAD miss rejected the take outright. It
  now falls back to the raw clip unless the peak is essentially silent
  (< −48 dBFS).

### Added

- **Test microphone** in General: records 1.2 s, reports the level in dBFS, and
  says plainly when the device is delivering silence.

## 0.1.3 — warmth, guidance, and a better ear

### Fixed

- **Crash on launch.** The new setup card asked for the recogniser before it
  was registered, and the command panicked instead of reporting "starting".

### Changed

- **Warm palette restored** behind the new shell: chrome `#14100c`, rail
  `#1a1511`, card `#211b15`, rows `#2a231b`, warm text. The layering and
  contrast stay; only the hue came back.
- **Setup card in the rail** — three steps (install Whisper, add a word, first
  dictation) with a progress bar. It disappears once all three are done.
- **Home has a right-hand column** with the figures, matching the reference
  layout: digits stacked in a card instead of a horizontal strip.
- **Recognition quality**: the sidecar is called with `-l en` (no more language
  auto-detection on short clips) and `--prompt "Vocabulary: …"` built from the
  Vocabulary pane, rebuilt whenever a word is added or removed.

Verified: `whisper-cli -l en --prompt "Vocabulary: Aryan Singh."` on the test
clip returns the exact sentence, exit 0.

## 0.1.2 — shell, trigger, and the bar that ate your clicks

### Fixed

- **The voice bar blocked the app underneath it.** The overlay window was
  560×260 and captured every click in that rectangle. It is now 460×150,
  click-through (`set_ignore_cursor_events`) and non-focusable, so the field you
  are typing in stays usable.
- **The bar could stay on screen forever.** An error (or a cancelled take) never
  hid the window. Errors and cancels now dismiss it.
- **Whisper invented text from silence.** When the VAD found no speech the whole
  recording was passed to the model, which answers with a stock sentence. No
  speech now means "Nothing heard", not a hallucinated transcript.

### Changed

- **New shell.** 54 px top bar (collapse, wordmark, theme, window controls),
  236 px rail collapsible to 56 px with icons, a single inset content card at
  1040 px, four neutral surfaces instead of one, and no promotional card or
  quit button in the rail.
- **Type.** Hanken Grotesk for the whole interface; EB Garamond only for the
  voice-bar transcript and the onboarding hero.
- **Caps Lock trigger with three gestures:** hold to talk, double-tap for
  hands-free, single tap to end. Caps Lock is swallowed while Aethr runs, so the
  caps state never flips.
- Version bump to 0.1.2.

## 0.1.1 — hotkey correctness

### Fixed

- **"Hold" hints showed the toggle combination.** Home, the voice bar and the
  idle hint read `hotkey` (Ctrl+Shift+Space) even in push-to-talk mode, so a
  hold-mode user was told to hold a tap combination. Every hold surface now
  reads `pttKey`, and the bar refreshes when settings change.
- **A bare spacebar was registered as a global hotkey.** Onboarding saved
  `{ mods: [], key: "Right Ctrl" }` as the *toggle* hotkey, and the key lookup
  fell back to `Space` for any name it did not recognise. Pressing space
  anywhere started a dictation.
  - Unknown key names now resolve to nothing.
  - A modifier-less combination is rejected before it can be registered.
  - Settings files carrying the broken value are repaired on launch, and the
    trigger is reset to `Ctrl+Shift+Space` in toggle mode so the app works
    immediately.
- **Push-to-talk never started when bound to Alt.** The hook only handled
  `WM_KEYDOWN`/`WM_KEYUP`; Alt and F10 arrive as `WM_SYSKEYDOWN`/`WM_SYSKEYUP`.
- **The toggle hotkey was never registered on some launches.** `rebind` could
  run before the hotkey thread published its id and quietly queue a request that
  nothing ever applied. It now waits for the thread and confirms the result.
- **Mode switching was cosmetic.** Toggle and push-to-talk are now mutually
  exclusive: choosing one disables the other.
- **"Change" did nothing.** It now captures a real key combination, validates
  it, saves it, and re-registers without a restart.
- **Push-to-talk had its own key.** It is now `pttKey`, independent of the
  toggle shortcut, and selectable (Right Ctrl, F8, F9, Caps Lock).
- **Alt is no longer offered as a push-to-talk key.** Holding Alt alone opens
  the menu bar in most apps and steals focus mid-dictation. A saved `LeftAlt`
  migrates to `F8`.
- **Injected input was ignored wholesale.** The hook now ignores only events
  Aethr itself synthesised (tagged via `dwExtraInfo`), so AutoHotkey,
  on-screen keyboards and accessibility tools work.
- **Hotkey failures were silent.** Registration errors and a blocked keyboard
  hook now surface as a toast instead of "nothing happens".

### Changed

- **Models can be downloaded individually.** Every row has its own Download
  action, Whisper Small (466 MB) is offered alongside Base and Tiny, and the
  install button is always present.
- Version bump to 0.1.1 so an upgrade is distinguishable from 0.1.0.

## 0.1.0 — first complete build

- Offline dictation: capture → VAD → Whisper/sidecar → rules → injection.
- Paper-and-ink design language (`DESIGN.md`), hand-drawn stroke mark.
- 251 workspace tests; MSI and NSIS installers.
