"use client";

import { useState } from "react";

const FAQS = [
  {
    q: "Is my voice uploaded anywhere?",
    a: "No. Recognition, cleanup and typing all happen on your PC. There is no account, no cloud and no telemetry. The only code in Aethr Flow that can open a network connection is the model downloader, and it only runs when you press Download.",
  },
  {
    q: "Does it work offline?",
    a: "Yes — that is the point. Once your speech model is on the machine, you can unplug the network and dictate all day. History, settings, vocabulary, snippets and profiles all live in %APPDATA%\\Aethr Flow on this PC.",
  },
  {
    q: "Which speech model does it use?",
    a: "Whisper Base is the recommended default: a one-click, resumable download that is checked against a pinned SHA-256 hash. Until you install it, Aethr Flow falls back to the Windows built-in recogniser so the app works with zero downloads — it is rougher, and Settings tells you plainly which engine is active.",
  },
  {
    q: "Where does it work?",
    a: "Anywhere you can type on Windows 10 or 11: Gmail and Outlook, Slack and Teams, Word and Notion, VS Code and JetBrains, Windows Terminal and PowerShell, browser address bars, AI chat boxes. No plugins and no per-app setup — it types wherever your cursor is.",
  },
  {
    q: "How is this different from built-in voice typing?",
    a: "Built-in dictation writes down everything, including the ums, the false starts and the sentence you took back. Aethr Flow cleans while it goes: fillers and stutters are removed, “three thirty p m” becomes 3:30 PM, retractions are honoured, and profiles change formatting to suit the app. A diff guard makes sure no cleanup step adds a word you didn’t say.",
  },
  {
    q: "What happens in a password field?",
    a: "Aethr Flow checks the focused field before typing. If it looks like a password input, nothing is typed and nothing is logged — the overlay simply says “Not typed: this looks like a password field.”",
  },
  {
    q: "Do I need an account or a subscription?",
    a: "No account, no card and no word cap. Aethr Flow is free during the 0.x beta. When 1.0 ships it becomes a one-time purchase — the planned personal licence is $39 — and beta users keep a 50% lifetime discount. Teams and air-gapped fleets get per-seat and site licences. There is no subscription.",
  },
  {
    q: "Why does Windows warn when I install it?",
    a: "The beta installer is not code-signed yet, so SmartScreen shows its usual “unknown publisher” warning. That is expected for now; signing is planned before the paid launch. There is also no auto-update in beta — the model downloader is the only thing that touches the network.",
  },
  {
    q: "What isn’t ready yet?",
    a: "Honest list for 0.1.11: voice detection is energy-based rather than Silero, the optional Tier 1 cleanup model ships off by default and needs its own sidecar, Parakeet is not wired up yet, and clipboard-paste injection restores text only. The changelog and README list the same limits — we’d rather you hear them from us.",
  },
];

export default function Faq() {
  const [open, setOpen] = useState<number | null>(0);

  return (
    <div className="faq-list">
      {FAQS.map((item, i) => {
        const isOpen = open === i;
        return (
          <div key={item.q} className={`faq-item ${isOpen ? "is-open" : ""}`}>
            <button
              type="button"
              className="faq-q"
              aria-expanded={isOpen}
              aria-controls={`faq-panel-${i}`}
              id={`faq-btn-${i}`}
              onClick={() => setOpen(isOpen ? null : i)}
            >
              <span className="faq-q-text serif">{item.q}</span>
              <span className="faq-icon" aria-hidden="true">
                <span />
                <span />
              </span>
            </button>
            <div
              className="faq-a"
              id={`faq-panel-${i}`}
              role="region"
              aria-labelledby={`faq-btn-${i}`}
              style={{ gridTemplateRows: isOpen ? "1fr" : "0fr" }}
            >
              <div className="faq-a-inner">
                <p>{item.a}</p>
              </div>
            </div>
          </div>
        );
      })}
    </div>
  );
}
