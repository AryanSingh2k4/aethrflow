"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { PlayIcon, ReplayIcon } from "./Icons";
import CurvedTicker from "./CurvedTicker";

const SENTENCE = "Can you send the deck to Priya before the review at 3:30 PM?";
const FLOW_PHRASE = SENTENCE + "\u00A0\u00A0·\u00A0\u00A0";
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

    setStatus("running");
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
  const idle = status === "idle";

  return (
    <div className={`speed-machine ${idle ? "" : "is-racing"}`}>
      <div className="speed-lanes">
        <div
          className={`speed-lane speed-lane-key ${!idle && typingDone ? "is-finished" : ""}`}
        >
          <div className="speed-lane-top">
            <span className="speed-lane-label">Keyboard</span>
            <span className="speed-lane-wpm serif">
              40 <em>wpm</em>
            </span>
          </div>
          <div className="speed-lane-mid">
            {idle ? (
              <div className="speed-ticker" aria-hidden="true">
                <div className="speed-ticker-track">
                  {[0, 1].map((copy) => (
                    <span key={copy}>
                      {SENTENCE}
                      {"\u00A0\u00A0·\u00A0\u00A0"}
                    </span>
                  ))}
                </div>
              </div>
            ) : (
              <p className="speed-live speed-live-key">
                {SENTENCE.slice(0, typingChars)}
                {!typingDone && <span className="caret" aria-hidden="true" />}
              </p>
            )}
          </div>
          <div className="speed-lane-bottom">
            <div className="speed-bar" aria-hidden="true">
              <span style={{ width: `${(typingChars / SENTENCE.length) * 100}%` }} />
            </div>
            <span className="speed-time">
              {idle ? "one key at a time" : typingDone ? `${typingSecs}s` : `${elapsed.toFixed(1)}s`}
            </span>
          </div>
        </div>

        <div
          className={`speed-lane speed-lane-flow ${!idle && flowDone ? "is-finished" : ""}`}
        >
          <div className="speed-lane-top">
            <span className="speed-lane-label">Aethr Flow</span>
            <span className="speed-lane-wpm serif">
              150 <em>wpm</em>
            </span>
          </div>
          <div className="speed-lane-mid">
            {idle ? (
              <>
                <CurvedTicker text={FLOW_PHRASE} id="speed" speed={64} />
                <div className="speed-pill" aria-hidden="true">
                  <span className="pill-live-dot" />
                  <span className="pill-wave">
                    {Array.from({ length: 9 }).map((_, i) => (
                      <span key={i} style={{ animationDelay: `${(i % 4) * 100}ms` }} />
                    ))}
                  </span>
                </div>
              </>
            ) : (
              <p className="speed-live speed-live-flow serif">
                {SENTENCE.slice(0, flowChars)}
                {flowDone && <span className="caret" aria-hidden="true" />}
              </p>
            )}
          </div>
          <div className="speed-lane-bottom">
            <div className="speed-bar speed-bar-flow" aria-hidden="true">
              <span style={{ width: `${(flowChars / SENTENCE.length) * 100}%` }} />
            </div>
            <span className="speed-time">
              {idle ? "one breath" : flowDone ? `${flowSecs}s` : `${elapsed.toFixed(1)}s`}
            </span>
          </div>
        </div>
      </div>

      <div className="speed-controls">
        <button type="button" className="btn speed-btn" onClick={start}>
          {status === "idle" ? <PlayIcon /> : <ReplayIcon />}
          {status === "idle" ? "Race them" : "Race again"}
        </button>
        <p className="speed-result" aria-live="polite">
          {status === "idle" && "Both lanes deliver the same sentence. Press race and watch."}
          {status === "running" && flowDone && !typingDone && (
            <>
              <strong>Speech landed.</strong> The keyboard is still going…
            </>
          )}
          {status === "running" && !flowDone && "And they’re off…"}
          {status === "done" && (
            <>
              <strong>Same message.</strong> Talking took about a quarter of the time, with zero
              spelling mistakes.
            </>
          )}
        </p>
      </div>
      <p className="speed-footnote">
        Typical speech runs 130 to 180 words a minute. Average typing sits around 40.
      </p>
    </div>
  );
}
