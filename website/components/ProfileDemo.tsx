"use client";

import { useState } from "react";

const PROFILES = [
  {
    id: "chat",
    label: "Chat",
    apps: "Slack · Teams · Discord",
    said: "hey um are we still on for lunch",
    typed: "Hey, are we still on for lunch?",
    note: "Casual by default. Fillers go; paragraphs only when you ask for them.",
  },
  {
    id: "email",
    label: "Email",
    apps: "Outlook · Gmail",
    said: "the budget is five thousand dollars",
    typed: "The budget is $5,000.",
    note: "Full sentences, tidy greetings, numbers written the way you’d send them.",
  },
  {
    id: "code",
    label: "Code",
    apps: "VS Code · JetBrains · Zed",
    said: "the budget is five thousand dollars",
    typed: "the budget is five thousand dollars",
    note: "No auto-capitals, no added punctuation, numbers stay exactly as spoken.",
  },
  {
    id: "terminal",
    label: "Terminal",
    apps: "Windows Terminal · PowerShell",
    said: "new paragraph ls dash la",
    typed: "new paragraph ls dash la",
    note: "Command words pass through literally. A stray “new paragraph” never presses Enter.",
  },
  {
    id: "search",
    label: "Search",
    apps: "Explorer · browser address bar",
    said: "best coffee near me",
    typed: "best coffee near me",
    note: "One line, no sentence punctuation. Nothing to clean up, nothing to surprise you.",
  },
];

export default function ProfileDemo() {
  const [active, setActive] = useState("email");
  const p = PROFILES.find((x) => x.id === active) ?? PROFILES[1];

  return (
    <div className="profile-demo">
      <div className="profile-tabs" role="tablist" aria-label="App profiles">
        {PROFILES.map((x) => (
          <button
            key={x.id}
            type="button"
            role="tab"
            aria-selected={x.id === active}
            className={`profile-tab ${x.id === active ? "is-active" : ""}`}
            onClick={() => setActive(x.id)}
          >
            {x.label}
          </button>
        ))}
      </div>

      <div className="profile-body" key={p.id}>
        <p className="profile-apps">{p.apps}</p>
        <div className="profile-row">
          <span className="mono-label">You said</span>
          <p className="profile-said serif">“{p.said}”</p>
        </div>
        <div className="profile-row">
          <span className="mono-label">Aethr types</span>
          <p className="profile-typed">{p.typed}</p>
        </div>
        <p className="profile-note">{p.note}</p>
      </div>
    </div>
  );
}
