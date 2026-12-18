"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { PlayIcon, ReplayIcon, WindowsGlyph } from "./Icons";

const SENTENCE = "Can you send the deck to Priya before the review at 3:30 PM?";
const TYPING_MS = 4200;
const FLOW_MS = 850;

type Status = "idle" | "running" | "done";

export default function SpeedRace() {
  const [status, setStatus] = useState<Status>("idle");
  const [typingChars, setTypingChars] = useState(0);
  const [flowChars, setFlowChars] = useState(0);
  const [elapsed, setElapsed] = useState(0);
  const raf = useRef<number | null>(null);

  const stop = useCallback(() => {
    if (raf.current !== null) {
      cancelAnimationFrame(raf.current);
      raf.current = null;
    }
  }, []);

  useEffect(() => stop, [stop]);

  const start = useCallback(() => {
    stop();
    const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    setStatus("running");
    setElapsed(0);
    setTypingChars(0);
    setFlowChars(0);

    if (reduce) {
      setTypingChars(SENTENCE.length);
      setFlowChars(SENTENCE.length);
      setElapsed(TYPING_MS / 1000);
      setStatus("done");
      return;
    }

    const t0 = performance.now();
    const tick = (now: number) => {
      const e = now - t0;
      const ty = Math.min(SENTENCE.length, Math.floor((SENTENCE.length * e) / TYPING_MS));
      const fl = Math.min(SENTENCE.length, Math.floor((SENTENCE.length * e) / FLOW_MS));
      setTypingChars(ty);
      setFlowChars(fl);
      setElapsed(e / 1000);
      if (e >= TYPING_MS) {
        setStatus("done");
        raf.current = null;
        return;
      }
      raf.current = requestAnimationFrame(tick);
    };
    raf.current = requestAnimationFrame(tick);
  }, [stop]);

  const typingDone = typingChars >= SENTENCE.length;
  const flowDone = flowChars >= SENTENCE.length;
  const typingSecs = (TYPING_MS / 1000).toFixed(1);
  const flowSecs = (FLOW_MS / 1000).toFixed(1);

  return (
    <div className="race-card">
      <div className="race-head">
        <div>
          <p className="mono-label">The same message, two ways</p>
          <p className="race-sentence serif">“{SENTENCE}”</p>
        </div>
        <button type="button" className="btn btn-ink btn-sm race-btn" onClick={start}>
          {status === "idle" ? <PlayIcon /> : <ReplayIcon />}
          {status === "idle" ? "Race them" : "Race again"}
        </button>
      </div>

      <div className="race-lanes">
        <div className={`race-lane ${status !== "idle" && typingDone ? "is-finished" : ""}`}>
          <div className="race-lane-head">
            <div className="race-lane-name">
              <span className="race-glyph race-glyph-key" aria-hidden="true">
                <WindowsGlyph />
              </span>
              <span>Keyboard</span>
            </div>
            <span className="race-meta">
              ~40 wpm ·{" "}
              <span className="race-time">
                {status === "idle" ? "—" : typingDone ? `${typingSecs}s` : `${elapsed.toFixed(1)}s`}
              </span>
            </span>
          </div>
          <div className="race-track">
            <span className="race-text">
              {SENTENCE.slice(0, typingChars)}
              {status !== "idle" && !typingDone && <span className="caret" aria-hidden="true" />}
            </span>
            {status === "idle" && (
              <span className="race-placeholder">One key at a time, one typo at a time.</span>
            )}
          </div>
          <div className="race-bar" aria-hidden="true">
            <span style={{ width: `${(typingChars / SENTENCE.length) * 100}%` }} />
          </div>
        </div>

        <div className={`race-lane race-lane-flow ${status !== "idle" && flowDone ? "is-finished" : ""}`}>
          <div className="race-lane-head">
            <div className="race-lane-name">
              <span className="race-glyph race-glyph-flow" aria-hidden="true">
                <span />
              </span>
              <span>Aethr Flow</span>
            </div>
            <span className="race-meta">
              ~150 wpm ·{" "}
              <span className="race-time">
                {status === "idle" ? "—" : flowDone ? `${flowSecs}s` : `${elapsed.toFixed(1)}s`}
              </span>
            </span>
          </div>
          <div className="race-track race-track-flow">
            <span className="race-text serif">
              {SENTENCE.slice(0, flowChars)}
              {status !== "idle" && flowDone && <span className="caret" aria-hidden="true" />}
            </span>
            {status === "idle" && (
              <span className="race-placeholder">Hold Caps Lock, say it once, let go.</span>
            )}
          </div>
          <div className="race-bar race-bar-flow" aria-hidden="true">
            <span style={{ width: `${(flowChars / SENTENCE.length) * 100}%` }} />
          </div>
        </div>
      </div>

      <div className="race-result" aria-live="polite">
        {status === "idle" && (
          <span>Both lanes deliver the exact same sentence. Press race and watch.</span>
        )}
        {status === "running" && flowDone && !typingDone && (
          <span>
            <strong>Speech landed.</strong> The keyboard is still going…
          </span>
        )}
        {status === "running" && !flowDone && <span>And they’re off…</span>}
        {status === "done" && (
          <span>
            <strong>Same message.</strong> Talking took about a quarter of the time — and zero
            spelling mistakes.
          </span>
        )}
      </div>
      <p className="race-footnote">
        Typical speech runs 130–180 words a minute. Average typing sits around 40.
      </p>
    </div>
  );
}
