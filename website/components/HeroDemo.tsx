"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { Keycap, ReplayIcon, Tick } from "./Icons";

type TokKind = "plain" | "filler" | "stutter" | "retract" | "change";

type Tok = { raw: string; kind: TokKind };

type Scenario = {
  id: "email" | "chat" | "code";
  label: string;
  profile: string;
  context: string;
  engine: string;
  tokens: Tok[];
  finalParts: { text: string; mark?: boolean }[];
  note: string;
};

const SCENARIOS: Scenario[] = [
  {
    id: "email",
    label: "Email",
    profile: "Email profile",
    context: "New message · To: Priya",
    engine: "On-device · Whisper Base",
    tokens: [
      { raw: "Um,", kind: "filler" },
      { raw: "can you send the", kind: "plain" },
      { raw: "the", kind: "stutter" },
      { raw: "deck to John, wait, scratch that,", kind: "retract" },
      { raw: "send it to Priya before the", kind: "plain" },
      { raw: "the", kind: "stutter" },
      { raw: "review at", kind: "plain" },
      { raw: "three thirty p m.", kind: "change" },
    ],
    finalParts: [
      { text: "Send it to Priya before the review at " },
      { text: "3:30 PM.", mark: true },
    ],
    note: "Retraction dropped · filler and stutter removed · time formatted",
  },
  {
    id: "chat",
    label: "Chat",
    profile: "Chat profile",
    context: "Message · #design",
    engine: "On-device · Whisper Base",
    tokens: [
      { raw: "hey", kind: "plain" },
      { raw: "um", kind: "filler" },
      { raw: "are we still on for lunch tomorrow? let's do", kind: "plain" },
      { raw: "twelve thirty", kind: "change" },
      { raw: "if that works for you", kind: "plain" },
    ],
    finalParts: [
      { text: "Hey, are we still on for lunch tomorrow? Let's do " },
      { text: "12:30", mark: true },
      { text: " if that works for you." },
    ],
    note: "Filler removed · sentence tidied · time formatted",
  },
  {
    id: "code",
    label: "Code",
    profile: "Code profile",
    context: "invoice.ts · VS Code",
    engine: "On-device · Whisper Base",
    tokens: [
      { raw: "camel case invoice total", kind: "change" },
      { raw: "equals", kind: "change" },
      { raw: "items", kind: "plain" },
      { raw: "dot", kind: "change" },
      { raw: "reduce", kind: "plain" },
      { raw: "open paren", kind: "change" },
      { raw: "sum,", kind: "plain" },
      { raw: "item", kind: "plain" },
      { raw: "arrow", kind: "change" },
      { raw: "sum", kind: "plain" },
      { raw: "plus", kind: "change" },
      { raw: "item", kind: "plain" },
      { raw: "dot", kind: "change" },
      { raw: "price,", kind: "plain" },
      { raw: "zero", kind: "change" },
      { raw: "close paren", kind: "change" },
    ],
    finalParts: [
      { text: "invoiceTotal", mark: true },
      { text: " = items.reduce((sum, item) => sum + item.price, " },
      { text: "0", mark: true },
      { text: ")" },
    ],
    note: "Casing and symbols resolved · no auto-capitalisation in Code",
  },
];

type Phase = "idle" | "listening" | "cleaning" | "done";

export default function HeroDemo() {
  const [scenarioId, setScenarioId] = useState<Scenario["id"]>("email");
  const [phase, setPhase] = useState<Phase>("idle");
  const [shown, setShown] = useState(0);
  const [cleaning, setCleaning] = useState(false);
  const [collapsed, setCollapsed] = useState(false);

  const timers = useRef<number[]>([]);
  const demoRef = useRef<HTMLDivElement | null>(null);
  const autoPlayed = useRef(false);

  const scenario = SCENARIOS.find((s) => s.id === scenarioId) ?? SCENARIOS[0];

  const clearTimers = useCallback(() => {
    for (const t of timers.current) window.clearTimeout(t);
    timers.current = [];
  }, []);

  const play = useCallback(
    (id: Scenario["id"]) => {
      clearTimers();
      const next = SCENARIOS.find((s) => s.id === id) ?? SCENARIOS[0];
      setScenarioId(id);
      setPhase("listening");
      setShown(0);
      setCleaning(false);
      setCollapsed(false);

      const reduce =
        typeof window !== "undefined" &&
        window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

      const push = (fn: () => void, ms: number) => {
        timers.current.push(window.setTimeout(fn, ms));
      };

      if (reduce) {
        push(() => setShown(next.tokens.length), 30);
        push(() => {
          setCleaning(true);
          setCollapsed(true);
        }, 80);
        push(() => setPhase("done"), 140);
        return;
      }

      const count = next.tokens.length;
      const step = Math.max(45, Math.min(105, 1450 / count));
      next.tokens.forEach((_, i) => {
        push(() => setShown(i + 1), 260 + i * step);
      });
      const spokenAt = 260 + count * step;
      push(() => {
        setCleaning(true);
        setPhase("cleaning");
      }, spokenAt + 420);
      push(() => setCollapsed(true), spokenAt + 420 + 560);
      push(() => setPhase("done"), spokenAt + 420 + 560 + 620);
    },
    [clearTimers]
  );

  useEffect(() => {
    const el = demoRef.current;
    if (!el) return;
    if (typeof IntersectionObserver === "undefined") {
      if (!autoPlayed.current) {
        autoPlayed.current = true;
        play("email");
      }
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting && !autoPlayed.current) {
            autoPlayed.current = true;
            play("email");
            io.disconnect();
          }
        }
      },
      { threshold: 0.35 }
    );
    io.observe(el);
    return () => io.disconnect();
  }, [play]);

  useEffect(() => clearTimers, [clearTimers]);

  return (
    <div className="hero-demo" ref={demoRef}>
      <div className="demo-card">
        <div className="demo-top">
          <div className="demo-top-left">
            <span className="demo-profile">{scenario.profile}</span>
            <span className="demo-context">{scenario.context}</span>
          </div>
          <span className="demo-engine">
            <span className="demo-engine-dot" aria-hidden="true" />
            {scenario.engine}
          </span>
        </div>

        <div className="demo-body">
          <div className="demo-block">
            <div className="demo-label">
              <span>You said</span>
              <span className="demo-label-aside">raw transcript</span>
            </div>
            <p className={`demo-raw serif ${phase === "idle" ? "is-placeholder" : ""}`} aria-live="polite">
              {phase === "idle" ? (
                "Hold Caps Lock and say what you mean…"
              ) : (
                scenario.tokens.map((tok, i) => {
                  const isStruck =
                    tok.kind === "filler" || tok.kind === "stutter" || tok.kind === "retract";
                  const cls = [
                    "tok",
                    i < shown ? "is-shown" : "",
                    cleaning && isStruck ? "is-striking" : "",
                    collapsed && isStruck ? "is-collapsed" : "",
                    cleaning && tok.kind === "change" ? "is-changed" : "",
                  ]
                    .filter(Boolean)
                    .join(" ");
                  return (
                    <span key={`${scenario.id}-${i}`}>
                      <span className={cls}>
                        <span className="tok-inner">{tok.raw}</span>
                      </span>
                      {i < scenario.tokens.length - 1 ? " " : ""}
                    </span>
                  );
                })
              )}
            </p>
          </div>

          <div className="demo-divider" aria-hidden="true">
            <span />
            <svg viewBox="0 0 24 24" width="18" height="18">
              <path
                d="M12 4v14m0 0-5-5m5 5 5-5"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.6"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            </svg>
            <span />
          </div>

          <div className="demo-block demo-block-final">
            <div className="demo-label">
              <span>Aethr writes</span>
              <span className="demo-label-aside">
                {phase === "done" ? (
                  <span className="demo-typed">
                    <Tick className="tick" /> typed at your cursor
                  </span>
                ) : phase === "cleaning" ? (
                  "tidying…"
                ) : (
                  "cleaned-up text"
                )}
              </span>
            </div>
            <p className={`demo-final serif ${phase === "done" ? "is-done" : ""}`}>
              {phase === "done" ? (
                <>
                  {scenario.finalParts.map((part, i) =>
                    part.mark ? (
                      <mark key={i} className="final-mark">
                        {part.text}
                      </mark>
                    ) : (
                      <span key={i}>{part.text}</span>
                    )
                  )}
                  <span className="caret" aria-hidden="true" />
                </>
              ) : (
                <span className="demo-waiting">
                  {phase === "cleaning"
                    ? "Crossing out the ums, collapsing the stutters, formatting what changed…"
                    : "The clean version will land here."}
                </span>
              )}
            </p>
            <p className="demo-note">{phase === "done" ? scenario.note : "\u00A0"}</p>
          </div>
        </div>

        <button
          type="button"
          className={`voice-pill phase-${phase}`}
          onClick={() => play(scenarioId)}
          aria-label="Replay dictation demo"
        >
          {phase === "idle" && (
            <>
              <Keycap>Caps Lock</Keycap>
              <span>Hold to dictate</span>
            </>
          )}
          {phase === "listening" && (
            <>
              <span className="pill-live-dot" aria-hidden="true" />
              <span className="pill-wave" aria-hidden="true">
                {Array.from({ length: 13 }).map((_, i) => (
                  <span key={i} style={{ animationDelay: `${(i % 5) * 90}ms` }} />
                ))}
              </span>
              <span className="pill-state">Listening</span>
              <Keycap className="keycap-ghost">Caps Lock</Keycap>
            </>
          )}
          {phase === "cleaning" && (
            <>
              <span className="pill-clean-dot" aria-hidden="true" />
              <span className="pill-state">Cleaning up</span>
            </>
          )}
          {phase === "done" && (
            <>
              <Tick className="pill-tick" />
              <span className="pill-state">Pasted</span>
              <span className="pill-hint">Ctrl+Alt+V to paste again</span>
            </>
          )}
        </button>
      </div>

      <div className="demo-controls">
        <div className="demo-tabs" role="tablist" aria-label="Dictation examples">
          {SCENARIOS.map((s) => (
            <button
              key={s.id}
              type="button"
              role="tab"
              aria-selected={s.id === scenarioId}
              className={`demo-tab ${s.id === scenarioId ? "is-active" : ""}`}
              onClick={() => play(s.id)}
            >
              {s.label}
            </button>
          ))}
        </div>
        <button type="button" className="demo-replay" onClick={() => play(scenarioId)}>
          <ReplayIcon />
          Replay
        </button>
      </div>
    </div>
  );
}
