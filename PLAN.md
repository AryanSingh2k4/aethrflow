# Aethr Flow — Plan v0.1.0

**Status:** D1–D12 locked (user-reviewed), P0 complete. Build started.

**Versioning (decided):** SemVer, starting at **0.1.0**. The 0.x line is pre-launch; **1.0.0 is the public paid launch**. The old "0.1.0 / 0.2.0" labels are retired everywhere — they conflicted with the roadmap (the cleanup LLM was labelled 0.2.0 but shipped before P6). Mapping: 0.1.0 = P2 core app (rules-only) · 0.2.0 = P3 LLM tier · 0.3.0 = P4 polish · 0.4.0 = P5 beta · 1.0.0 = P6 launch.

**Changelog v0.1.0** (decisions, this revision): D12 rewritten — **enterprise is in scope for 0.1.0**, not a v2 fork · D9 rewritten — **free during beta, paid at launch**; pricing model recorded · version scheme reset to 0.1.0 · spec bugs from review fixed in code (start-over scope, rule 1/8 precedence, `IsPassword` contract).

**Build status (0.1.0, implemented):** capture + resampling + energy VAD · Windows Speech / whisper-sidecar / mock recognisers · rules engine · diff guard · optional Tier 1 cleaner (off by default) · unicode typing with paste fallback · UIA password guard · live hotkey rebinding · elevation refusal · snippets + vocabulary wired into the pipeline · retention pruning on launch · resumable verified model downloads · Ed25519 offline licence crate · NSIS + MSI installers. **251 tests.**
**Design (0.1.0):** replaced the dark-glass language with *paper and ink* — EB Garamond + Hanken Grotesk, light default, flat colour, hand-drawn voice bar. Authority: `DESIGN.md`; reference: `docs/design-notes.html`.
Deliberate deviations, recorded honestly: (a) D2's *shipping* recogniser is the Windows engine, not Parakeet — no hosted ONNX export with a measured RTF yet; (b) Tier 1 ships configured-off — the guard is proven, the model is not bundled; (c) Silero VAD is replaced by an adaptive energy VAD until the ONNX runtime is added.

**Changelog v1.2** (from external review): Terminal newlines footgun fixed · Qwen3 thinking-mode disable (D3) · PTT mechanism + elevated-window UX named (D5) · G4 made falsifiable · G6 added · diff guard made concrete · "start over" session/utterance scope defined · overlay focus-stealing styles · SendInput cost honesty · history retention + password-field refusal · eval property tests · injection matrix extended · Bluetooth/WebView2 caveats · cold-start gate in P1 · streaming decision (D11) · enterprise fork (D12) · timeline re-baselined 6–9 months · private cohort moved to P3 · costs section added · pricing stance revised (D9) · name kept with accepted risk (D8). Disposition in REVIEW.md.
**One-liner:** Windows dictation that runs fully offline: hold a key, speak, get cleaned-up text typed where your cursor is — fast, private, and never wrong.

---

## 1. Positioning

| Question | Call | Reasoning |
|---|---|---|
| Who is it for? | Professionals **and developers** dictating anywhere on Windows — email, docs, chat, IDEs, terminals — from day one. | Biggest audience, thinnest local-first competition on Windows. |
| Wedge vs Wispr Flow ($12/mo, cloud-first, $81M-funded) | **Local-only, private.** "Your voice never leaves this machine." Honest caveat: on-device ASR is commoditizing — the near-term moat is execution quality (rules, diff guard, speed) plus switching costs (dictionary, snippets, per-app config). **Enterprise/regulated is now track B of 0.1.0 (D12)**, not a v2 fork. | Don't out-polish them; out-trust them — and out-execute. |
| Core promise | Speed + trust: text appears in ~1s and is *exactly what you said*, cleaned. | Reliability is the product, not a feature. |

### Wispr Flow practices we adopt

- Invisible auto-polish: punctuation, casing, filler removal — no modes to remember for everyday dictation.
- Works system-wide in every text field; zero per-app setup to get value.
- Speed as a feature: release key → text appears, sub-second feel (honest note: Wispr's *perceived* speed also uses live streaming text — we show a waveform instead, see D11).
- One-hotkey undo restoring the raw transcript.
- Personal dictionary for names and jargon (0.2.0: auto-suggest from user corrections).
- Snippets: spoken short forms expand to canned text (0.2.0 — cheap, high-value).
- Tone matches context: chat ≠ email ≠ code ≠ terminal (see §5 Context awareness).
- Privacy as the headline, verifiable: local-only models, no telemetry, offline statement in-app.

**Golden rules (testable invariants, enforced by the eval suite):**
- **G1 — never invent.** Output may not contain content words absent from the transcript.
- **G2 — never destroy.** Output may only delete: fillers, stutters, spoken commands, and text explicitly retracted by a cue.
- **G3 — degrade, never block.** If a tier is slow or fails, skip it. The user always gets text.
- **G4 — offline, falsifiably.** Zero outbound connections after model download, except a user-toggled update check (documented exception in privacy copy). Verified by a CI job running a full session under a socket-blocking harness; diagnostics ship only via opt-in "copy diagnostics" local export.
- **G5 — context never surprises.** The active profile is always visible and overridable; context changes formatting only, never meaning.
- **G6 — ambiguous transforms stay as spoken.** Number/time/email conversion is OFF in Code, Terminal, and Search profiles; "three thirty p m" stays as spoken there. Per-profile toggles.

---

## 2. Architecture (unchanged from v1, one big phasing change)

```
Hotkey → cpal (16kHz mono) → Silero VAD → Parakeet ASR (on release)
       → Tier 0: rules engine (pure Rust, <1ms)
       → [0.2.0: Tier 1: cleanup LLM → diff guard]
       → inject → SQLite history (silent)
```

State machine: `idle → recording → transcribing → cleaning → injecting → idle` (+ `error`, `undo`).

### The big call: the cleanup LLM moves out of 0.1.0

Original plan had llama.cpp in the MVP. **Revised: 0.1.0 is rules-only; LLM lands in 0.2.0.**

Why:
- Parakeet TDT 0.6B **v2 already outputs punctuation and capitalization** (verify on model card in P1). The LLM's remaining 0.1.0 job would be only fuzzy self-corrections — a rare case.
- Removing llama.cpp from 0.1.0 cuts ~500MB from downloads, seconds off the worst-case latency, the crash surface, and the single biggest "invented text" risk — while *keeping* the differentiator (retraction handling) via deterministic rules.
- The diff-guard machinery is identical either way; it just ships one release later.
- Counterargument (recorded honestly): correction UX is the differentiator, and rules-only handles only *explicit* cancels well. Mitigation: strong cue support in 0.1.0 rules; revisit at gate P2.

---

## 3. Locked decisions (D1–D12)

| # | Decision | Choice | Alternatives rejected |
|---|---|---|---|
| D1 | App shell | Tauri 2, tray-first: tray icon + recording overlay + one settings window | Electron (heavy); pure native tray (settings UI too clunky) |
| D2 | ASR | **0.1.0 ships the Windows desktop recogniser** (SAPI, via a PowerShell sidecar) as the default: it is already installed, works with the network unplugged, and needs no 600 MB download. **Target: Parakeet TDT 0.6B v2 int8** via sherpa-onnx (`sherpa-rs`), English-only, behind the same `aethr_asr::Engine` trait, once the ONNX export is hosted and its RTF is measured. Whisper via `whisper-cli.exe` sidecar is the user-configurable middle path | Raw `ort` (weeks of tokenizer/fbank/beam-search work); Whisper in-process (slower, no better for short dictation); shipping only Parakeet (blocks the first run behind a 600 MB download) |
| D3 | Cleanup LLM | **0.2.0**: Qwen3-0.6B **Instruct** Q4_K_M via llama.cpp **sidecar process**, prompt-only control, greedy decoding. **Thinking mode explicitly disabled** (Qwen3 defaults it on — unhandled, it burns the 2.5s cue-case budget on reasoning tokens); `max_tokens` clamped to ~1.2× transcript tokens | Boutique models (S1-mini/Quill/Tidy/Evoo — licenses unverified, re-evaluate later); linked `llama-cpp-2` (crash coupling, maintenance risk) |
| D4 | Injection | `SendInput` unicode typing default; clipboard-paste mode as fallback (restore clipboard after); per-app override table | Paste-only (clobbers clipboard, breaks in apps with non-Ctrl-V paste keys); enigo (extra dep, no gain) |
| D5 | Hotkey | Both push-to-talk and toggle; default toggle on a user-chosen key. **Mechanism named:** toggle = `RegisterHotKey`; PTT = `WH_KEYBOARD_LL` low-level hook (RegisterHotKey has no key-up event, can't bind modifier-only keys). LL hooks are watched by EDR/anti-cheat software — documented in-app. When the focused window is elevated, hook *and* injection are dead: overlay detects it and says "Aethr can't hear you here — this window is elevated" instead of failing silently | Double-tap-Fn style (needs its own hook, defer) |
| D6 | Distribution | Small installer (~40MB); models download on first run with SHA-256 + resume; offline afterward | Bundling (1.5GB installer blocks the "try in 2 minutes" moment; bundle option added later for enterprise) |
| D7 | Privacy | SQLite local history (raw + final), no telemetry, visible offline statement, export/delete controls | — |
| D8 | Naming | **"Aethr Flow"** — kept deliberately, risk accepted (user decision). The "Flow" second word collides with Wispr Flow in the same category: probable trademark friction, guaranteed SEO loss. **Formal trademark search + SEO check is a P6 gate** before any launch spend | Dropping "Flow" (rejected — user decision); lowercase styling (rejected) |
| D9 | Monetization | **Free during beta (0.x), paid at 1.0.0.** No account, no card, no word cap while in beta — the whole product works, so beta feedback is about the product, not a quota. Beta participants keep a **50% lifetime discount** on whatever the 1.0 price is (stated in-app during beta, so the switch is never a betrayal). Pricing model at 1.0.0: **one-time personal license $39** (matches the "no subscription" promise) + **per-seat annual for teams/enterprise** (D12) + **site license** for air-gapped orgs. Licence enforcement is **offline**: Ed25519-signed key file, no activation server, no phone-home (G4). CC-BY-4.0 attribution in About page | Word-capped free tier (copies Wispr's 2,000 words/week and contradicts "your machine"); monthly subscription for consumers (fights the positioning); online activation (breaks G4) |
| D10 | Context engine | 0.1.0: foreground-app profiles (bundled defaults + user overrides), mode visible in overlay, manual cycle hotkey. 0.2.0: field-level signals via UI Automation + browser URL, LLM tone matching, selection-edit mode | Cloud context rewriting (violates offline promise); full AI context in 0.1.0 (violates latency budget) |
| D11 | Live preview | 0.1.0 overlay shows **waveform/level meter + state — no live text** (Parakeet TDT is a full-utterance model; Wispr's perceived speed partly comes from streaming text, which needs a second, streaming model). Streaming preview is a v1.x option, decided by P1 measurements | Live streaming text in 0.1.0 (wrong model class, doubles scope) |
| D12 | Market | **Dual-track from 0.1.0.** Track A (consumer): professionals + developers, self-serve, one-time licence — the volume and the feedback loop. Track B (**enterprise/regulated**: legal, healthcare, finance, gov, defense, air-gapped) is **in scope now**, not a v2 fork — it is the only segment where cloud dictation is *prohibited*, and the only path where Wispr is structurally excluded rather than out-marketed. Enterprise needs are built into 0.1.0's architecture, not bolted on: **offline model bundle** (D6 must support it), **signed MSI + silent/GPO install**, **offline signed volume licence** (D9), **data-flow/security one-pager**, **invoicing/PO + no-Stripe path**, and **no data processor at all** — nothing leaves the machine, so there is no DPA/DPIA burden, which is our strongest procurement argument. Sales motion begins at P4 with 2–3 design-partner conversations, not cold outreach | Consumer-only launch (throws away the only defensible segment); enterprise-first (procurement cycles don't fit a solo dev's runway — hence dual-track, consumer funds it) |

---

## 4. Rules engine spec (Tier 0 — the 0.1.0 heart)

Every rule is a small pure function with unit tests. Order matters; runs as a pipeline:

1. **Dictation commands:** "new line/paragraph", "period/comma/question mark", "in quotes/parentheses" → structural edits.
2. **Retraction handling:**
   - *Cancel cues* ("scratch that", "never mind that"): delete from **utterance start** through the cue — utterance-scoped by default.
   - *"start over"*: **session-scoped** — wipes everything since the last injection boundary, confirmed in the overlay; never a side effect of a plain "never mind". Scope is defined here so it's never ambiguous at runtime.
   - *Non-cancel cues* ("actually", "wait", "no sorry", "I mean"): keep both clauses, strip the cue word itself. Safe-but-awkward by policy; LLM improves this in 0.2.0.
3. **Fillers:** uh, um, like (only at clause edges initially — "like" mid-clause is semantic, don't touch), you know, sort of (configurable).
4. **Stutter collapse:** repeated ≤2-word sequences ("I I", "we we should we should") — collapse; keep emphatic repetition ("very, very") when separated by punctuation. When unsure, keep.
5. **Numbers/times/dates:** "three thirty p m" → 3:30 PM; "five thousand" → 5,000; emails/URLs spoken ("john at gmail dot com"). Parakeet may already emit digits — rules run *after* ASR and only fix what's still spoken-form.
6. **Custom dictionary:** user term → canonical form, applied on transcript tokens (fuzzy match on sounds-alike spelled variants).
7. **Sentence cleanup:** capitalize sentence starts, "i" → "I", ensure terminal punctuation.
8. **Spoken code conventions** (Code/Terminal profiles only): casing commands ("camel case foo bar" → fooBar, "snake case" → foo_bar, "kebab case", "all caps", "cap X") and symbol words ("open paren", "close bracket", "equals", "dot", "underscore", "slash"). Auto-capitalization and sentence punctuation are OFF in these profiles; user casing is preserved.

Each profile is **data, not code paths**: a config struct (capitalization on/off, sentence punctuation, paragraph commands, filler stripping, multi-line allowed, code conventions) consumed by the same pipeline.

**Diff guard spec (ships in 0.2.0, defined now — concrete, testable):** normalize both texts (case, punctuation, number formatting, whitespace). Guard = **the content-word multiset of the LLM output must be a sub-multiset of the input's, in order**; deletions allowed only for tokens the rules engine already flagged as retractable (fillers, stutters, command words, retracted spans); normalization explains everything else. Any new content word, reordered content word, or unflagged deletion → discard LLM output, use rules output. ~300 lines, pure Rust, heavily tested.

---

## 5. Context awareness (knows where you're typing)

Wispr's core magic — output adapts to the destination — rebuilt locally, in three levels:

| Level | Ships | Signal (Win32/UIA) | Effect |
|---|---|---|---|
| **L0 — app profiles** | 0.1.0 | Foreground process path (`GetForegroundWindow` → exe) | Profile selects rules config; overlay shows active mode |
| **L1 — field signals** | 0.2.0 | UI Automation control type (single-line vs multi-line), browser URL (Gmail vs Docs vs omnibox) | Search/omnibox → raw single line; subject vs body; chat input vs thread |
| **L2 — text context** | 0.2.0+ | Selection + surrounding text where UIA exposes it | Selection-edit: select text, speak an instruction, LLM rewrites under diff guard; tone-matching prompts |

**Bundled profiles (0.1.0):**

| Profile | Matches | Behavior |
|---|---|---|
| Chat | Slack, Teams, Discord, WhatsApp | Casual; fillers stripped; paragraphs only on command |
| Email | Outlook, Gmail, Thunderbird | Formal; full sentences; greeting capitalization ("hi john" → "Hi John,") |
| Prose | Word, Obsidian, Notion, Docs | Default rule set + paragraph commands |
| Code | VS Code, JetBrains, Zed, Sublime | No auto-caps, no sentence punctuation, casing preserved, spoken casing/symbol conventions |
| Terminal | Windows Terminal, PowerShell, cmd | Code-like; **structural commands OFF, their words pass through literally** — a newline here is Enter, i.e. execution ("new paragraph ls dash la" must never become a command). Newlines only via the explicit spoken command "execute" (presses Enter). No auto-caps, casing preserved, symbol conventions active |
| Search | Explorer, browser omnibox | Single line, no punctuation |
| Generic | everything else | Sensible defaults; unknown app never maps to Code |

**Guardrails:** mode always visible in the overlay · hotkey cycles profiles manually · user per-app overrides beat bundled defaults · detection failure falls back to Generic, never silently re-formats · **password fields: UIA `IsPassword` → never inject, never log, overlay says so** (checked on every injection, all profiles).

---

## 6. Models & licenses (⚠ = verify in P1 before depending)

| Component | Model | License | Size (est.) | Note |
|---|---|---|---|---|
| ASR | Parakeet TDT 0.6B v2 int8 | CC-BY-4.0 ⚠ | ~400–500MB | Punctuation + caps built in ⚠ |
| VAD | Silero VAD v5 | MIT | ~2MB | Battle-tested |
| Cleanup (0.2.0) | Qwen3-0.6B **Instruct** Q4_K_M (thinking off) | Apache-2.0 | ~380MB | Safe default; boutique models re-evaluated only after license check |
| Lite profile (later) | Moonshine base | MIT ⚠ | ~200MB | No punctuation — needs heavier rules |

---

## 7. Performance targets (revised to be honest)

The original 500ms target was optimistic. Budget on an 8GB CPU-only laptop, rules-only path, ~2s utterance:

| Stage | Cost |
|---|---|
| VAD end-detection tail | ~100–150ms |
| Parakeet int8 CPU inference (RTF ~0.1–0.3, ⚠ measure) | ~200–600ms |
| Rules | <1ms |
| Injection (typing) | ~20–80ms for short text. **Honesty:** unicode `SendInput` = 2 events/char at ~1–3ms — a 500-char email can take 1s+, and some Electron apps drop rapid input. Long text: chunked sends + settle delays + paste-mode fallback; surrogate pairs handled |

**0.1.0 targets:** median ≤ 1.0s, p95 ≤ 2.0s end-of-speech→text on 8GB CPU; stretch ≤ 500ms on modern 4-core+. RSS ≤ 1.5GB active, ≤ 150MB idle (no LLM in 0.1.0 — idle is trivially small).
**0.2.0 adds:** cue-utterances p95 ≤ 2.5s; RSS ≤ 2.5GB; LLM sidecar killed after 5min idle.

**Environmental caveats:** Bluetooth headsets in HFP mode mangle quality and add latency — resample with `rubato`, and budget device-change recovery (the "survives sleep/mic-change" gate is its own rabbit hole, not a checkbox). The "~40MB installer" assumes WebView2 Evergreen is present; a stale Win10 box adds ~100MB+ via the bootstrapper — soften the "try in 2 minutes" claim accordingly.

---

## 8. Failure-mode walkthrough (how 0.1.0 behaves on real cases)

| You say | ASR gives | 0.1.0 outputs | Tier |
|---|---|---|---|
| "hey um can you send the report to John on Tuesday" | "Hey, um, can you send the report to John on Tuesday?" | "Hey, can you send the report to John on Tuesday?" | Rules |
| "send it to John, wait, scratch that, send it to Mary" | … | "Send it to Mary." (pre-cue span deleted) | Rules |
| "send it to John actually send it to Mary" | … | "Send it to John, actually send it to Mary." — safe but awkward; 0.2.0 LLM cleans to "Send it to Mary." under diff guard | Rules → 0.2.0 LLM |
| "let's meet at three thirty p m" | … | "Let's meet at 3:30 PM." | Rules |
| "new paragraph the budget is five thousand dollars confirmed" | … | "\n\nThe budget is $5,000, confirmed." | Rules |
| "I I think we we should wait" | … | "I think we should wait." | Rules |
| "new paragraph ls dash la" (in Terminal) | … | typed literally: "new paragraph ls dash la" — command words pass through (G6); only "execute" produces Enter | Rules (Terminal) |
| "the budget is five thousand dollars" (in VS Code) | … | "the budget is five thousand dollars" — number conversion OFF in Code (G6); the same utterance in Word gives "$5,000" | Rules (Code vs Prose) |
| (any dictation aimed at a password field) | — | **nothing injected, nothing logged**; overlay: "Target is a password field" | Guardrail |

---

## 9. Testing strategy (no training set needed)

- **Eval suite: ~300 text cases** in YAML: 120 clean (must-not-change beyond normalization) · 60 fillers/stutters · 60 corrections/cues · 30 numbers/times/emails/URLs · 30 dictation commands. Each case: input, expected_final, flags. One Rust integration test runs all cases on every change and reports exact-match / over-edit / meaning-change rates. Same suite doubles as the LLM eval in 0.2.0. Cases also run per-profile: the same utterance must capitalize in Prose but preserve casing in Code.
- **Property tests (cheap, catch whole bug classes):** idempotence — `rules(rules(x)) == rules(x)` for every case; fuzz — random token streams never panic and never emit a content word absent from input; plus a **generated** no-op corpus of clean sentences, not just the 120 hand-written ones.
- **History handling:** default retention 30 days (user choice: 7 / 30 / off), one-click wipe, DB under the user profile; dictations aimed at password fields are never stored. Unencrypted forever-transcripts are a bigger privacy liability than the telemetry we refuse.
- **20 recorded WAVs** through the full pipeline on real hardware.
- **Injection matrix:** Chrome, Edge, Slack, Teams, Word, VS Code, Notepad, Windows Terminal, PowerShell, Obsidian, Gmail-in-browser, **plus: password fields (refuse), Excel, Google Docs canvas, RDP, VMs, an emoji/CJK/RTL row, and clipboard-manager races (retry + `OpenClipboard` handling for the paste fallback)**. Elevated windows: overlay detects and says "this window is elevated" — don't fight UIPI in v1.
- **Hardware gate:** latency + RSS measured on a real 8GB CPU-only laptop each phase.

---

## 10. Roadmap with gates (solo dev, full-time ≈ 6–9 months to polished launch)

| Phase | When | Output | Gate to pass before next phase |
|---|---|---|---|
| **P0 Decide** | now | This doc reviewed & vetoed/accepted | Your sign-off |
| **P1 Feasibility** | wk 1–2 | CLI harness: mic→VAD→Parakeet int8→rules→print, latency/RAM logging | RTF ≤ 0.35 on 8GB CPU · **cold-start wall-clock for a 2s clip measured and acceptable** (at 2s, fixed overhead dominates — RTF flatters) · RSS ≤ 1.2GB · punctuation confirmed · license cards read |
| **P2 Core app** | wk 2–10 | Tray app end-to-end rules-only, hotkey (toggle + LL-hook PTT), injection with elevation detection, SQLite with retention, app-class context profiles + overlay (waveform meter, `WS_EX_NOACTIVATE \| WS_EX_TOOLWINDOW` — **the overlay never takes foreground**) | median ≤ 1.0s · 300-case suite green · injection matrix green · profile detection correct across app matrix · survives sleep/mic-change (budgeted, not assumed) |
| **P3 LLM tier** | wk 8–14 | llama.cpp sidecar, diff guard, ngram speculative decoding ⚠, context-aware prompts (L1 field signals), selection-edit mode, snippets. **First real users here: 5–10 person private cohort on the P3 build** — the first impression must not be the rules-only compromise | 0 meaning-changes on 300 cases · cue-case p95 ≤ 2.5s · RAM ≤ 2.5GB · cohort reports no rage-quit bugs |
| **P4 Polish** | wk 14–20 | Dictionary UI, undo, settings, per-app overrides, updater, code signing (**cert ordered at P3 start** — weeks of lead time) | 30 beta testers recruited |
| **P5 Beta** | wk 20–30 | Iterate on real failures | **no unhandled panics across the 300-case suite + beta logs from opted-in users** (G4 stays falsifiable — no hidden telemetry) · correction failures < 1% |
| **P6 Launch** | wk 30+ | Site (**pricing decided before this page is built** — D9), payments, support; **trademark search + SEO check cleared (D8)** | — |

Compress by cutting: undo polish, lite profile, snippets, L1 field signals. Never cut: rules tests, diff guard, injection matrix.

---

## 11. Costs & business essentials (previously missing entirely)

| Item | Cost | When |
|---|---|---|
| Code signing cert (OV/EV) | ~$200–400/yr, weeks of lead time | **Order at P3 start** — a keyboard-hook + mic app that's unsigned gets SmartScreen-red and AV-quarantined |
| Domain + landing/docs hosting | ~$15–60/yr + free tiers | P6 |
| Updater infrastructure | Static file host / GitHub Releases | P4 |
| Trademark search (D8) | $0–500 (DIY search → attorney if clean) | Before any P6 spend |
| Launch pricing | One-time license $29–49 candidate — decided before P6 site (D9) | P5 |

---

## 12. Risks, ranked

1. **Text injection compatibility** — the #1 operational risk of every dictation app. Mitigation: two injection modes + per-app overrides + matrix tested from P2, not P4.
2. **Low-end CPU latency** — if Parakeet int8 RTF > 0.35 on 8GB, the value prop weakens. Mitigation: measure in P1 *before* app work; fallback lite profile (Moonshine).
3. **ASR errors on names/accents** — rules can't fix what ASR mis-hears. Mitigation: custom dictionary (biggest lever), hotwords if decoder supports ⚠, honest "edit before send" affordance.
4. **Solo scope creep** — the 0.1.0 cut list above is the defense.
5. **License drift** — CC-BY-4.0 attribution and any boutique-model adoption need a recorded license review.
6. **Competition** — Wispr moves fast. Our moat is local-only trust + reliability; ship P5 at latest.
7. **Context mis-detection** — wrong profile silently reformats output. Mitigation: visible mode indicator, manual cycle hotkey, conservative fallback to Generic, per-app overrides.
8. **EDR/AV friction** — a keyboard-hook + microphone app looks suspicious to security software. Mitigation: code signing early (cert at P3 start), LL hook documented in-app, "copy diagnostics" instead of background telemetry.

---

## 13. Open questions (remaining)

1. **Your six example sentences** from the original brief — paste them; they seed the eval suite.
2. **Undo semantics:** plain Ctrl+Z injection (unreliable in some apps) vs "restore raw transcript to clipboard + notify" — my lean is the latter, called via a dedicated hotkey.

Resolved: name = **Aethr Flow** kept, risk accepted (D8) ✓ · scope = general + dev, both in 0.1.0 ✓ · pricing = **free during beta (0.x), paid at 1.0.0**, $39 one-time personal + per-seat team/enterprise, offline signed licence (D9) ✓ · market = **dual-track: consumer + enterprise from 0.1.0** (D12) ✓ · versioning = SemVer from 0.1.0, 1.0.0 = paid launch ✓.
