"use client";

import { useEffect, useRef, useState } from "react";
import { Keycap, Tick } from "./Icons";

const STEPS = [
  {
    n: "01",
    title: "Speak naturally",
    body: "Ramble, pause, change your mind mid-sentence. Fillers, stutters and “scratch that” are handled — you don’t have to perform for the microphone.",
    tag: "No modes to remember",
  },
  {
    n: "02",
    title: "Aethr tidies as you speak",
    body: "A local rules engine crosses out the ums, collapses stutters, resolves “three thirty p m” to 3:30 PM and honours retractions — in under a millisecond. Nothing is invented; the diff guard proves it.",
    tag: "Rules engine · under 1 ms",
  },
  {
    n: "03",
    title: "It lands where your cursor is",
    body: "The cleaned text is typed into whatever app has focus — Gmail, Slack, Word, VS Code, Windows Terminal — then saved to local history. Ctrl+Alt+V pastes your newest take again.",
    tag: "No plugins · no per-app setup",
  },
];

const EDITS = [
  { kind: "Filler", before: "um,", after: "removed", tone: "strike" },
  { kind: "Stutter", before: "the the", after: "the", tone: "plain" },
  { kind: "Retraction", before: "deck to John, wait, scratch that,", after: "dropped", tone: "strike" },
  { kind: "Time", before: "three thirty p m", after: "3:30 PM", tone: "mark" },
];

export default function HowItWorks() {
  const [active, setActive] = useState(0);
  const [inView, setInView] = useState(false);
  const [auto, setAuto] = useState(true);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const el = wrapRef.current;
    if (!el) return;
    if (typeof IntersectionObserver === "undefined") {
      setInView(true);
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) setInView(entry.isIntersecting);
      },
      { threshold: 0.25 }
    );
    io.observe(el);
    return () => io.disconnect();
  }, []);

  useEffect(() => {
    const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    if (reduce) {
      setAuto(false);
      return;
    }
    if (!inView || !auto) return;
    const t = window.setTimeout(() => setActive((a) => (a + 1) % STEPS.length), 6200);
    return () => window.clearTimeout(t);
  }, [active, inView, auto]);

  return (
    <div className="how-grid" ref={wrapRef}>
      <div className="how-steps" role="tablist" aria-label="How Aethr Flow works">
        {STEPS.map((s, i) => (
          <button
            key={s.n}
            type="button"
            role="tab"
            aria-selected={active === i}
            className={`how-step ${active === i ? "is-active" : ""}`}
            onClick={() => {
              setActive(i);
              setAuto(true);
            }}
          >
            <span className="how-step-num">{s.n}</span>
            <span className="how-step-main">
              <span className="how-step-title serif">{s.title}</span>
              <span className="how-step-body">{s.body}</span>
              <span className="how-step-tag">{s.tag}</span>
            </span>
            {active === i && auto && (
              <span className="how-progress" aria-hidden="true">
                <span key={active} />
              </span>
            )}
          </button>
        ))}
      </div>

      <div className={`how-stage stage-${active}`} aria-live="polite">
        <div className="how-stage-inner" key={active}>
          {active === 0 && (
            <div className="stage-panel stage-speak">
              <div className="stage-caption">
                <span className="mono-label">Live on your desktop</span>
                <span className="stage-chip">
                  <Keycap>Caps Lock</Keycap> hold to talk
                </span>
              </div>
              <div className="stage-voice-pill">
                <span className="pill-live-dot" aria-hidden="true" />
                <span className="pill-wave" aria-hidden="true">
                  {Array.from({ length: 19 }).map((_, i) => (
                    <span key={i} style={{ animationDelay: `${(i % 7) * 80}ms` }} />
                  ))}
                </span>
                <span className="pill-state">Listening</span>
              </div>
              <p className="stage-quote serif">
                “so <span className="stage-filler">um</span> can you send the the deck to Priya
                before the review on <span className="stage-filler">uh</span> Friday”
              </p>
              <p className="stage-note">
                Ramble. Pause. Correct yourself. The bar only moves while you speak.
              </p>
            </div>
          )}

          {active === 1 && (
            <div className="stage-panel stage-clean">
              <div className="stage-caption">
                <span className="mono-label">What the rules engine just did</span>
                <span className="stage-chip">under 1 ms · on this PC</span>
              </div>
              <ul className="edit-ledger">
                {EDITS.map((e, i) => (
                  <li key={e.kind} style={{ animationDelay: `${140 + i * 130}ms` }}>
                    <span className="edit-kind">{e.kind}</span>
                    <span className="edit-arrow" aria-hidden="true">
                      →
                    </span>
                    <span className="edit-before serif">{e.before}</span>
                    <span className={`edit-after edit-${e.tone}`}>
                      {e.tone === "strike" ? (
                        <>
                          <span className="edit-struck">{e.after}</span>
                        </>
                      ) : (
                        e.after
                      )}
                    </span>
                  </li>
                ))}
              </ul>
              <div className="guard-note">
                <span className="guard-seal">
                  <Tick />
                </span>
                <div>
                  <strong>Diff guard: every word traces back to you.</strong>
                  <p>
                    If a cleanup step can’t prove it came from your speech, it is thrown away.
                    130 eval cases run on every change.
                  </p>
                </div>
              </div>
            </div>
          )}

          {active === 2 && (
            <div className="stage-panel stage-land">
              <div className="stage-caption">
                <span className="mono-label">Wherever your cursor blinks</span>
                <span className="stage-chip">Email profile · Gmail</span>
              </div>
              <div className="land-window">
                <div className="land-top">
                  <span className="demo-profile">New message</span>
                  <span className="demo-context">To: Priya</span>
                </div>
                <p className="land-text serif">
                  Send it to Priya before the review at <mark className="final-mark">3:30 PM.</mark>
                  <span className="caret" aria-hidden="true" />
                </p>
                <div className="land-foot">
                  <span className="land-pill">
                    <Tick className="tick" /> Pasted
                  </span>
                  <span className="land-shortcut">
                    <Keycap>Ctrl</Keycap>
                    <span>+</span>
                    <Keycap>Alt</Keycap>
                    <span>+</span>
                    <Keycap>V</Keycap>
                    <span>pastes it again</span>
                  </span>
                </div>
              </div>
              <p className="stage-note">
                No plugin, no integration, no “connect your account”. If you can type there,
                Aethr can dictate there.
              </p>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
