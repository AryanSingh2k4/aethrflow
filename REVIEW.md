# REVIEW.md — external review disposition (Plan v1.1 → v1.2)

Source: detailed critique of Plan v1.1 ("engineering strong, business thin, four technical bugs"). This file records what was applied, what was modified, and what was rejected — so the reasoning survives.

## Applied as-is

| Item | Now lives in |
|---|---|
| Terminal newlines footgun (Enter = execution) | §5 Terminal profile, §8 walkthrough |
| Qwen3 thinking-mode default on → Instruct variant, thinking disabled, max_tokens clamp | D3, §6 |
| RegisterHotKey can't do PTT → LL hook named; EDR note; elevated-window detection UX | D5, P2 |
| G4 unfalsifiable (crash-gate needed telemetry) → falsifiable offline invariant, CI socket-block test, "copy diagnostics" | G4, P5 |
| Overlay focus stealing → `WS_EX_NOACTIVATE`/`WS_EX_TOOLWINDOW`, never takes foreground | P2 |
| SendInput unicode cost honesty; chunking + paste fallback + surrogate pairs | §7 |
| G6 — ambiguous transforms stay as spoken (numbers/emails in Code/Terminal/Search) | Golden rules, §5, §8 |
| Diff guard concrete multiset spec (output ⊆ input content words, in order, flagged deletions only) | §4 |
| "start over" session vs utterance scope defined | §4 |
| Eval property tests: idempotence + fuzz + generated no-op corpus | §9 |
| Injection matrix extended (password fields, RDP, VMs, Excel, GDocs canvas, emoji/CJK/RTL, clipboard-manager races) | §9 |
| History retention defaults + never-log-password-fields | §9, §5 |
| Bluetooth HFP + device-change recovery budgeted; WebView2 installer caveat | §7 |
| Cold-start wall-clock gate added to P1 (RTF flatters at 2s clips) | P1 |
| Streaming decision: waveform overlay in v1.0, live text = v1.x option (D11) | D11 |
| Timeline re-baselined to 6–9 months; "survives sleep/mic-change" budgeted | §10 |
| First real users moved to P3 (5–10 person private cohort) | P3 |
| Costs & business essentials section added (cert, domain, updater, TM search, pricing decision point) | §11 |
| EDR/AV friction added as risk #8 | §12 |

## Modified (applied with changes)

| Review's recommendation | What we did instead | Why |
|---|---|---|
| Pivot the wedge to regulated/air-gapped enterprise orgs | Recorded as **v2 strategic fork (D12)**; v1 stays consumer-first | Procurement cycles, compliance paperwork, and a sales motion don't fit a solo v1; air-gapped buyers can't do first-run model downloads, which breaks D6. Diagnosis accepted, prescription scaled to team size |
| Ship the LLM as an optional lazy-loaded add-on in v1.0 | **P3 private cohort (5–10 users)** on the LLM build before P4 polish | Re-architecting v1.0 to lazy-load llama.cpp reintroduces the crash/latency surface D3 removed; the cohort fixes the first-impression problem without scope creep |

## Rejected / corrected

| Claim | Correction |
|---|---|
| "Code signing is absent from the plan entirely" | Factually wrong — it was in P4's output. The real gap (no cost model, no lead-time plan) is fixed in §11 |
| "D9 blocks you from building the P6 site" | Accepted the substance; resolved by user decision: pricing silent through beta, launch price decided before the site is built (D9) |

## User decisions recorded 2026-11

- **Pricing:** silent during beta, decide before launch; one-time license $29–49 leading candidate (D9)
- **Name:** "Aethr Flow" kept, trademark/SEO risk accepted and gated at P6 (D8)

## Still open

1. The user's six example sentences (seed the eval suite)
2. Undo semantics (Ctrl+Z vs clipboard-restore) — lean: clipboard-restore on a dedicated hotkey
