"use client";

import { useCallback, useEffect, useRef, useState, useSyncExternalStore, type CSSProperties, type ReactNode } from "react";
import { ArrowDown, Keycap, Tick } from "./Icons";

type Tok = { raw: string; kind: "plain" | "filler" | "stutter" | "retract" | "change" };

const TOKENS: Tok[] = [
  { raw: "Um,", kind: "filler" },
  { raw: "can you send the", kind: "plain" },
  { raw: "the", kind: "stutter" },
  { raw: "deck to John, wait, scratch that,", kind: "retract" },
  { raw: "send it to Priya before the", kind: "plain" },
  { raw: "the", kind: "stutter" },
  { raw: "review at", kind: "plain" },
  { raw: "three thirty p m.", kind: "change" },
];

const FINAL_PARTS: { text: string; mark?: boolean }[] = [
  { text: "Send it to Priya before the review at " },
  { text: "3:30 PM.", mark: true },
];
const FINAL_TOTAL = FINAL_PARTS.reduce((n, p) => n + p.text.length, 0);

const TITLES = [
  { pre: "Speak ", em: "naturally." },
  { pre: "It edits ", em: "as you speak." },
  { pre: "It lands ", em: "where you type." },
];

const SUBS = [
  "Ramble, pause, correct yourself. Fillers, stutters and “scratch that” are understood, not written down.",
  "A local rules engine crosses out the ums, collapses stutters, resolves times and honours retractions in under a millisecond.",
  "Clean text is typed into whatever app has focus, then kept in local history. No plugins, no per-app setup.",
];

const STEP_LABELS = ["Speak", "Tidy", "Land"];
const GOTO = [0.04, 0.43, 0.86];

function isStruckKind(kind: Tok["kind"]) {
  return kind === "filler" || kind === "stutter" || kind === "retract";
}

function WaveBars({ count = 12 }: { count?: number }) {
  return (
    <span className="pill-wave" aria-hidden="true">
      {Array.from({ length: count }).map((_, i) => (
        <span key={i} style={{ animationDelay: `${(i % 5) * 90}ms` }} />
      ))}
    </span>
  );
}

function StoryPill({ act, pasted }: { act: number; pasted?: boolean }) {
  if (act === 0) {
    return (
      <div className="voice-pill story-pill phase-listening" aria-hidden="true">
        <span className="pill-live-dot" />
        <WaveBars count={13} />
        <span className="pill-state">Listening</span>
        <Keycap className="keycap-ghost">Caps Lock</Keycap>
      </div>
    );
  }
  if (act === 1) {
    return (
      <div className="voice-pill story-pill phase-cleaning" aria-hidden="true">
        <span className="pill-clean-dot" />
        <span className="pill-state">Cleaning up</span>
      </div>
    );
  }
  return (
    <div className={`voice-pill story-pill ${pasted ? "phase-done" : "phase-cleaning"}`} aria-hidden="true">
      {pasted ? (
        <>
          <Tick className="pill-tick" />
          <span className="pill-state">Pasted</span>
          <span className="pill-hint">Ctrl+Alt+V to paste again</span>
        </>
      ) : (
        <>
          <span className="pill-clean-dot" />
          <span className="pill-state">Typing</span>
        </>
      )}
    </div>
  );
}

function PanelSpeak({ sub }: { sub: number }) {
  const litCount = Math.min(
    TOKENS.length,
    Math.floor(Math.min(1, Math.max(0, sub)) * (TOKENS.length + 0.8))
  );
  return (
    <div className="story-panel">
      <p className="story-raw serif">
        {TOKENS.map((tok, i) => (
          <span key={i} className={`stok k-${tok.kind} ${i < litCount ? "is-lit" : ""}`}>
            <span className="stok-inner">
              {tok.raw}
              {i < TOKENS.length - 1 ? " " : ""}
            </span>
          </span>
        ))}
      </p>
      <div className="story-legend" aria-hidden="true">
        <span className="lg lg-filler">
          <i />
          Filler
        </span>
        <span className="lg lg-retract">
          <i />
          Retraction
        </span>
        <span className="lg lg-change">
          <i />
          Formatted
        </span>
        <span className="story-legend-note">colour arrives as you speak</span>
      </div>
    </div>
  );
}

function PanelClean({ sub }: { sub: number }) {
  const striking = sub >= 0.14;
  const collapsed = sub >= 0.44;
  const changed = sub >= 0.26;
  const chips = [
    { label: "Filler removed", at: 0.16, mark: false },
    { label: "Stutter collapsed", at: 0.3, mark: false },
    { label: "Retraction dropped", at: 0.44, mark: false },
    { label: "Time formatted", at: 0.58, mark: true },
  ];
  return (
    <div className="story-panel">
      <p className="story-raw story-raw-clean serif">
        {TOKENS.map((tok, i) => {
          const cls = [
            "stok",
            `k-${tok.kind}`,
            "is-lit",
            striking && isStruckKind(tok.kind) ? "is-striking" : "",
            collapsed && isStruckKind(tok.kind) ? "is-collapsed" : "",
            changed && tok.kind === "change" ? "is-changed" : "",
          ]
            .filter(Boolean)
            .join(" ");
          return (
            <span key={i} className={cls}>
              <span className="stok-inner">
                {tok.raw}
                {i < TOKENS.length - 1 ? " " : ""}
              </span>
            </span>
          );
        })}
      </p>
      <div className="story-chips">
        {chips.map((c) => (
          <span
            key={c.label}
            className={`story-chip ${sub >= c.at ? "is-on" : ""} ${c.mark ? "is-mark" : ""}`}
          >
            <Tick />
            {c.label}
          </span>
        ))}
      </div>
      <div className={`story-guard ${sub >= 0.7 ? "is-on" : ""}`}>
        <span className="guard-seal">
          <Tick />
        </span>
        <p>
          <strong>Diff guard:</strong> every surviving word traces back to your speech. Optional
          LLM cleanup never gets the last word.
        </p>
      </div>
    </div>
  );
}

function PanelLand({ sub }: { sub: number }) {
  const clamped = Math.min(1, Math.max(0, sub));
  const typed = Math.floor(Math.min(1, clamped / 0.55) * FINAL_TOTAL);
  const pasted = clamped >= 0.72;
  let remaining = typed;
  const rendered: ReactNode[] = FINAL_PARTS.map((part, i) => {
    const take = Math.max(0, Math.min(part.text.length, remaining));
    remaining -= take;
    if (!take) return null;
    return part.mark ? (
      <mark className="final-mark" key={i}>
        {part.text.slice(0, take)}
      </mark>
    ) : (
      <span key={i}>{part.text.slice(0, take)}</span>
    );
  });
  return (
    <div className="story-panel story-panel-land">
      <div className="land-window story-composer">
        <div className="land-top">
          <span className="demo-profile">Email profile</span>
          <span className="demo-context">New message · To: Priya</span>
          <span className="demo-engine">
            <span className="demo-engine-dot" />
            On-device
          </span>
        </div>
        <p className="land-text serif story-final-text">
          {typed > 0 ? (
            rendered
          ) : (
            <span className="demo-waiting">Cleaned text will land at your cursor…</span>
          )}
          <span className="caret" aria-hidden="true" />
        </p>
        <div className="land-foot">
          <span className={`land-pill ${pasted ? "is-on" : ""}`}>
            <Tick className="tick" /> {pasted ? "Pasted" : "Typing"}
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
    </div>
  );
}

function renderPanel(act: number, sub: number) {
  if (act === 0) return <PanelSpeak sub={sub} />;
  if (act === 1) return <PanelClean sub={sub} />;
  return <PanelLand sub={sub} />;
}

const REDUCED_MOTION = "(prefers-reduced-motion: reduce)";

function subscribeMotion(listener: () => void) {
  const media = window.matchMedia(REDUCED_MOTION);
  media.addEventListener("change", listener);
  return () => media.removeEventListener("change", listener);
}

export default function ScrollStory() {
  const [progress, setProgress] = useState(0);
  const isStatic = useSyncExternalStore(
    subscribeMotion,
    () => window.matchMedia(REDUCED_MOTION).matches,
    () => false,
  );
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const stickyRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (isStatic) return;

    let raf = 0;
    const update = () => {
      raf = 0;
      const wrap = wrapRef.current;
      const sticky = stickyRef.current;
      if (!wrap || !sticky) return;
      const top = parseFloat(getComputedStyle(sticky).top) || 84;
      const rect = wrap.getBoundingClientRect();
      const total = Math.max(1, wrap.offsetHeight - sticky.offsetHeight);
      const scrolled = Math.min(total, Math.max(0, top - rect.top));
      setProgress(Math.round((scrolled / total) * 1000) / 1000);
    };
    const onScroll = () => {
      if (!raf) raf = requestAnimationFrame(update);
    };
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", onScroll);
    return () => {
      window.removeEventListener("scroll", onScroll);
      window.removeEventListener("resize", onScroll);
      if (raf) cancelAnimationFrame(raf);
    };
  }, [isStatic]);

  const goTo = useCallback((idx: number) => {
    const wrap = wrapRef.current;
    const sticky = stickyRef.current;
    if (!wrap || !sticky) return;
    const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    const top = parseFloat(getComputedStyle(sticky).top) || 84;
    const wrapTop = wrap.getBoundingClientRect().top + window.scrollY;
    const total = wrap.offsetHeight - sticky.offsetHeight;
    window.scrollTo({
      top: wrapTop - top + GOTO[idx] * total,
      behavior: reduce ? "auto" : "smooth",
    });
  }, []);

  if (isStatic) {
    return (
      <div className="story story-static">
        {[0, 1, 2].map((i) => (
          <div className="story-static-item" key={i}>
            <div className="story-head">
              <h3 className="story-title serif">
                {TITLES[i].pre}
                <em>{TITLES[i].em}</em>
              </h3>
              <p className="story-sub">{SUBS[i]}</p>
            </div>
            <div className="story-card">
              <div className="story-card-top">
                <div className="story-steps">
                  <span className="story-step is-active">
                    <span className="story-step-n">0{i + 1}</span>
                    {STEP_LABELS[i]}
                  </span>
                </div>
              </div>
              <div className="story-stage">{renderPanel(i, 1)}</div>
              <StoryPill act={i} pasted />
            </div>
          </div>
        ))}
      </div>
    );
  }

  const act = progress < 1 / 3 ? 0 : progress < 2 / 3 ? 1 : 2;
  const sub = Math.min(1, Math.max(0, (progress - act / 3) * 3));
  const finalSub = act === 2 ? sub : 0;

  return (
    <div className="story" ref={wrapRef}>
      <div className="story-sticky" ref={stickyRef}>
        <div className="story-head">
          <p className="kicker kicker-center">
            <span>02</span> How it works
          </p>
          <h3 className="story-title serif" key={`title-${act}`}>
            {TITLES[act].pre}
            <em>{TITLES[act].em}</em>
          </h3>
          <p className="story-sub" key={`sub-${act}`}>
            {SUBS[act]}
          </p>
        </div>

        <div className="story-card">
          <div className="story-card-top">
            <div className="story-steps" role="tablist" aria-label="How Aethr Flow works">
              {STEP_LABELS.map((label, i) => (
                <button
                  key={label}
                  type="button"
                  role="tab"
                  aria-selected={act === i}
                  className={`story-step ${act === i ? "is-active" : ""}`}
                  onClick={() => goTo(i)}
                >
                  <span className="story-step-n">0{i + 1}</span>
                  {label}
                </button>
              ))}
            </div>
            <span className="story-hint" aria-hidden="true">
              {act < 2 ? "keep scrolling" : "ready to send"}
              {act < 2 && <ArrowDown />}
            </span>
          </div>

          <div className="story-stage" key={`stage-${act}`}>
            {renderPanel(act, sub)}
          </div>

          <div key={`pill-${act}`}>
            <StoryPill act={act} pasted={finalSub >= 0.72} />
          </div>
        </div>

        <div className="story-track" aria-hidden="true">
          <span style={{ transform: `scaleX(${progress})` } as CSSProperties} />
        </div>
      </div>
    </div>
  );
}
