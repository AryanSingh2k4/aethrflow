"use client";

import { useState, type KeyboardEvent } from "react";
import { Mark } from "./Brand";

const FAQS = [
  {
    q: "Is my voice uploaded anywhere?",
    a: "No. Recognition, cleanup and typing all happen on your PC. There is no account, no cloud and no telemetry. The only code in Aethr Flow that can open a network connection is the model downloader, and it only runs when you press Download.",
  },
  {
    q: "Does it work offline?",
    a: "Yes, that is the point. Once your speech model is on the machine, you can unplug the network and dictate all day. History, settings, vocabulary, snippets and profiles all live in %APPDATA%\\Aethr Flow on this PC.",
  },
  {
    q: "Which speech model does it use?",
    a: "Whisper Base is the recommended default: a one-click, resumable download that is checked against a pinned SHA-256 hash. Until you install it, Aethr Flow falls back to the Windows built-in recogniser so the app works with zero downloads. It is rougher, and Settings tells you plainly which engine is active.",
  },
  {
    q: "Where does it work?",
    a: "Anywhere you can type on Windows 10 or 11: Gmail and Outlook, Slack and Teams, Word and Notion, VS Code and JetBrains, Windows Terminal and PowerShell, browser address bars, AI chat boxes. No plugins and no per-app setup. It types wherever your cursor is.",
  },
  {
    q: "How is this different from built-in voice typing?",
    a: "Built-in dictation writes down everything, including the ums, the false starts and the sentence you took back. Aethr Flow cleans while it goes: fillers and stutters are removed, “three thirty p m” becomes 3:30 PM, retractions are honoured, and profiles change formatting to suit the app. A diff guard makes sure no cleanup step adds a word you didn’t say.",
  },
  {
    q: "What happens in a password field?",
    a: "Aethr Flow checks the focused field before typing. If it looks like a password input, nothing is typed and nothing is logged. The overlay simply says “Not typed: this looks like a password field.”",
  },
  {
    q: "Do I need an account or a subscription?",
    a: "No account, no card and no word cap. Aethr Flow is free during the 0.x beta. When 1.0 ships it becomes a one-time purchase: the planned personal licence is $39, and beta users keep a 50% lifetime discount. Teams and air-gapped fleets get per-seat and site licences. There is no subscription.",
  },
  {
    q: "Why does Windows warn when I install it?",
    a: "The beta installer is not code-signed yet, so SmartScreen shows its usual “unknown publisher” warning. That is expected for now; signing is planned before the paid launch. There is also no auto-update in beta. The model downloader is the only thing that touches the network.",
  },
  {
    q: "What isn’t ready yet?",
    a: "Honest list for 0.1.12: voice detection is energy-based rather than Silero, the optional Tier 1 cleanup model ships off by default and needs its own sidecar, Parakeet is not wired up yet, and clipboard-paste injection restores text only. The changelog and README list the same limits, because we’d rather you hear them from us.",
  },
];

export default function Faq() {
  const [active, setActive] = useState(0);
  const item = FAQS[active];

  const onKeyDown = (e: KeyboardEvent<HTMLButtonElement>, idx: number) => {
    let next: number | null = null;
    if (e.key === "ArrowDown") next = (idx + 1) % FAQS.length;
    if (e.key === "ArrowUp") next = (idx - 1 + FAQS.length) % FAQS.length;
    if (e.key === "Home") next = 0;
    if (e.key === "End") next = FAQS.length - 1;
    if (next === null) return;
    e.preventDefault();
    setActive(next);
    const el = document.getElementById(`faq-tab-${next}`);
    el?.focus();
  };

  return (
    <div className="faq-shell">
      <aside className="faq-side">
        <p className="faq-side-title serif">Questions</p>
        <div
          className="faq-nav"
          role="tablist"
          aria-label="Frequently asked questions"
          aria-orientation="vertical"
        >
          {FAQS.map((f, i) => (
            <button
              key={f.q}
              type="button"
              id={`faq-tab-${i}`}
              role="tab"
              aria-selected={active === i}
              aria-controls="faq-answer-panel"
              tabIndex={active === i ? 0 : -1}
              className={`faq-nav-item ${active === i ? "is-active" : ""}`}
              onClick={() => setActive(i)}
              onKeyDown={(e) => onKeyDown(e, i)}
            >
              {f.q}
            </button>
          ))}
        </div>
      </aside>

      <div
        className="faq-main"
        id="faq-answer-panel"
        role="tabpanel"
        aria-live="polite"
        aria-labelledby={`faq-tab-${active}`}
      >
        <p className="faq-side-title serif faq-main-title">Answer</p>
        <p className="faq-current" key={`q-${active}`}>
          {item.q}
        </p>
        <div className="faq-answer-card" key={`a-${active}`}>
          <p>{item.a}</p>
        </div>
        <div className="faq-mark">
          <span className="faq-mark-badge">
            <Mark />
          </span>
          <span>Cleaned on this PC</span>
        </div>
      </div>
    </div>
  );
}
