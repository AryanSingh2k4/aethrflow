import * as React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Mic } from "lucide-react";

import {
  Button,
  Card,
  FixChip,
  HotkeyKeys,
  Kbd,
  Stat,
} from "@/components/ui";
import { bridge } from "@/lib/api";
import { durationLabel, greeting, hotkeyLabel, nf, pttLabel, relTime } from "@/lib/format";
import type { Dictation, DictationEvent, Profile, Settings, Stats } from "@/lib/types";

const EASE = [0.22, 1, 0.36, 1] as const;

function appInitial(app: string): string {
  return app.trim().charAt(0).toUpperCase() || "A";
}

function LatencyValue({ ms }: { ms: number }) {
  return (
    <>
      {ms}
      <span
        style={{
          fontFamily: "var(--font-sans)",
          fontSize: 13,
          fontWeight: 500,
          color: "var(--text-secondary)",
          marginLeft: 3,
        }}
      >
        ms
      </span>
    </>
  );
}

function Loading() {
  return (
    <div aria-busy style={{ paddingTop: 58 }}>
      <div
        style={{
          width: 280,
          height: 40,
          borderRadius: 6,
          background: "var(--ink-750)",
          opacity: 0.65,
        }}
      />
      <div
        style={{
          width: 390,
          height: 40,
          borderRadius: 6,
          background: "var(--ink-750)",
          opacity: 0.4,
          marginTop: 10,
        }}
      />
      <div
        style={{
          width: 120,
          height: 10,
          borderRadius: 5,
          background: "var(--ink-750)",
          opacity: 0.35,
          marginTop: 44,
        }}
      />
    </div>
  );
}

export function HomeView() {
  const [settings, setSettings] = React.useState<Settings | null>(null);
  const [stats, setStats] = React.useState<Stats | null>(null);
  const [dictations, setDictations] = React.useState<Dictation[]>([]);
  const [profiles, setProfiles] = React.useState<Profile[]>([]);
  const [preview, setPreview] = React.useState<{
    raw: string;
    final: string;
    latencyMs: number;
  } | null>(null);
  const [trying, setTrying] = React.useState(false);
  const [stoppingTry, setStoppingTry] = React.useState(false);
  const tryListener = React.useRef<(() => void) | null>(null);
  const tryRaw = React.useRef("");
  const tryActive = React.useRef(false);
  const [setup, setSetup] = React.useState({ whisper: false, words: false });

  React.useEffect(() => {
    let alive = true;
    Promise.all([
      bridge.getSettings(),
      bridge.getStats(),
      bridge.listDictations(),
      bridge.getProfiles(),
      bridge.modelRuntime(),
      bridge.listTerms(),
    ])
      .then(([s, st, ds, ps, runtime, terms]) => {
        if (!alive) return;
        setSettings(s);
        setStats(st);
        setDictations([...ds].sort((a, b) => b.at - a.at));
        setProfiles(ps);
        setSetup({
          whisper: runtime.whisper === true || runtime.engine !== "windows-speech",
          words: terms.length > 0,
        });
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  const tryIt = React.useCallback(async () => {
    if (tryActive.current) {
      if (!stoppingTry) {
        setStoppingTry(true);
        try {
          const stopped = await bridge.stopDictation();
          if (!stopped) {
            tryActive.current = false;
            tryListener.current?.();
            tryListener.current = null;
            setTrying(false);
            setStoppingTry(false);
          }
        } catch {
          tryActive.current = false;
          tryListener.current?.();
          tryListener.current = null;
          setTrying(false);
          setStoppingTry(false);
        }
      }
      return;
    }

    if (!bridge.isTauri) {
      tryActive.current = true;
      setTrying(true);
      try {
        const result = await bridge.testDictation();
        if (tryActive.current) setPreview(result);
      } catch {
        /* Preview mode has no native error surface. */
      } finally {
        tryActive.current = false;
        setTrying(false);
      }
      return;
    }

    tryActive.current = true;
    tryRaw.current = "";
    setTrying(true);
    setStoppingTry(false);
    try {
      const { listen } = await import("@tauri-apps/api/event");
      const offRaw = await listen<string>("aethr://dictation-raw", (event) => {
        tryRaw.current = event.payload;
      });
      let startAccepted = false;
      let sawRecording = false;
      let queuedEvents: DictationEvent[] = [];
      const consumeEvent = (event: DictationEvent) => {
        if (!sawRecording) {
          if (event.phase === "recording") {
            sawRecording = true;
            setStoppingTry(false);
          }
          return;
        }
        if (event.phase === "transcribing" || event.phase === "cleaning") {
          setStoppingTry(true);
        }
        if (event.phase === "done") {
          setPreview({
            raw: tryRaw.current,
            final: event.text ?? "",
            latencyMs: event.latencyMs ?? 0,
          });
          tryActive.current = false;
          tryListener.current?.();
          tryListener.current = null;
          setTrying(false);
          setStoppingTry(false);
        } else if (event.phase === "error") {
          tryActive.current = false;
          tryListener.current?.();
          tryListener.current = null;
          setTrying(false);
          setStoppingTry(false);
        } else if (event.phase === "idle") {
          tryActive.current = false;
          tryListener.current?.();
          tryListener.current = null;
          setTrying(false);
          setStoppingTry(false);
        }
      };
      const offDictation = await bridge.onDictation((event) => {
        if (!startAccepted) queuedEvents.push(event);
        else consumeEvent(event);
      });
      tryListener.current = () => {
        offRaw();
        offDictation();
      };
      if (!tryActive.current) {
        tryListener.current();
        tryListener.current = null;
        return;
      }
      const started = await bridge.startDictation();
      if (!started) {
        tryActive.current = false;
        tryListener.current?.();
        tryListener.current = null;
        setTrying(false);
        setStoppingTry(false);
        return;
      }
      startAccepted = true;
      for (const event of queuedEvents) consumeEvent(event);
      queuedEvents = [];
    } catch {
      tryActive.current = false;
      tryListener.current?.();
      tryListener.current = null;
      setTrying(false);
      setStoppingTry(false);
    }
  }, [stoppingTry]);

  React.useEffect(() => () => {
    const wasActive = tryActive.current;
    tryActive.current = false;
    tryListener.current?.();
    if (wasActive && bridge.isTauri) void bridge.stopDictation().catch(() => {});
  }, []);

  const profileLabel = React.useCallback(
    (id: Dictation["profile"]) =>
      profiles.find((p) => p.id === id)?.label ?? "Generic",
    [profiles]
  );

  const goHistory = () => {
    window.location.hash = "#/history";
  };

  if (!settings || !stats) return <Loading />;

  const recent = dictations.slice(0, 3);
  const pushToTalk = settings.mode === "push-to-talk";
  const triggerLabel = pushToTalk ? pttLabel(settings.pttKey) : hotkeyLabel(settings.hotkey);

  const setupSteps = [
    {
      key: "model",
      done: setup.whisper,
      hint: "Whisper is one click away, and far more accurate.",
      cta: "Install Whisper",
      pane: "models",
    },
    {
      key: "word",
      done: setup.words,
      hint: "Add a name or term it keeps getting wrong.",
      cta: "Add a word",
      pane: "vocabulary",
    },
    {
      key: "first",
      done: recent.length > 0,
      hint: `Hold ${triggerLabel} and say something.`,
      cta: "Try it",
      pane: "",
    },
  ];
  const remaining = setupSteps.filter((step) => !step.done);
  const nextStep = remaining[0];

  const runStep = () => {
    if (!nextStep) return;
    if (nextStep.pane) window.location.hash = `#/${nextStep.pane}`;
    else void tryIt();
  };

  const figures: { value: React.ReactNode; label: string }[] = [
    { value: nf(stats.wordsToday), label: "words today" },
    { value: durationLabel(stats.timeSavedMin), label: "time saved" },
    { value: <LatencyValue ms={stats.avgLatencyMs} />, label: "average latency" },
    { value: nf(stats.correctionsFixed), label: "fixes made" },
  ];

  return (
    <div style={{ paddingTop: 14 }}>
      {/* ---- greeting ---- */}
      <header style={{ paddingTop: 6 }}>
        <h1
          style={{
            fontFamily: "var(--font-display)",
            fontWeight: 400,
            fontSize: 50,
            lineHeight: 1.05,
            letterSpacing: "-0.015em",
            color: "var(--text-strong)",
            margin: 0,
          }}
        >
          {greeting()}.
          <span style={{ display: "block", color: "var(--text-tertiary)" }}>
            What are we writing?
          </span>
        </h1>
      </header>

      {/* ---- setup + try it ---- */}
      {remaining.length > 0 && (
        <div className="home-setup">
          <div style={{ minWidth: 0 }}>
            <b className="home-setup__title">
              {remaining.length === 1
                ? "One step left."
                : `${remaining.length} steps left.`}
            </b>
            <p className="home-setup__body">{nextStep!.hint}</p>
            <div className="home-setup__dots">
              {setupSteps.map((step) => (
                <i key={step.key} data-done={step.done} />
              ))}
            </div>
          </div>
          <Button variant="solid" onClick={runStep}>
            {nextStep!.cta}
          </Button>
        </div>
      )}

      <button
        type="button"
        className="home-try"
        onClick={() => void tryIt()}
        disabled={stoppingTry || (trying && !bridge.isTauri)}
      >
        <span className="home-try__quote">
          {trying
            ? "Listening…"
            : `Click here, hold ${triggerLabel}, and say something.`}
        </span>

        <span className="home-try__pill">
          <span className="home-try__dot" data-live={trying} />
          <span className="home-try__wave" aria-hidden>
            {[4, 9, 16, 22, 12, 18, 8, 4, 11, 20, 14, 6, 10, 17, 9, 4].map(
              (height, index) => (
                <i key={index} style={{ height }} />
              )
            )}
          </span>
          <span className="home-try__key">{triggerLabel}</span>
        </span>

        <span className="home-try__foot">
          <span>Runs on this PC. Nothing you say is sent anywhere.</span>
          <span className="home-try__hint">
            <Kbd>{triggerLabel}</Kbd>
            {pushToTalk ? " hold, or double-tap to keep listening" : " to start"}
          </span>
        </span>
      </button>

      {preview && (
        <div className="home-preview" aria-live="polite">
          <div className="home-preview__head">
            <span>Latest take</span>
            <span>{preview.latencyMs} ms</span>
          </div>
          {preview.raw && <p className="home-preview__raw">{preview.raw}</p>}
          <p className="home-preview__final">{preview.final}</p>
        </div>
      )}

      {/* ---- figures, one quiet line ---- */}
      <div className="home-figures">
        {figures.map((figure) => (
          <div key={figure.label} className="home-figure">
            <b>{figure.value}</b>
            <span>{figure.label}</span>
          </div>
        ))}
      </div>
      {/* ---- recent ---- */}
      <section style={{ marginTop: 50 }}>
        <div className="row between" style={{ marginBottom: 2 }}>
          <h2 className="h3">Recent</h2>
          <Button
            variant="ghost"
            size="sm"
            onClick={goHistory}
            style={{ paddingRight: 0 }}
          >
            History
          </Button>
        </div>

        {recent.length === 0 ? (
          <div
            style={{
              display: "flex",
              alignItems: "flex-start",
              gap: 10,
              padding: "22px 0",
              borderTop: "1px solid var(--line)",
              borderBottom: "1px solid var(--line)",
            }}
          >
            <Mic
              size={16}
              style={{ color: "var(--text-tertiary)", marginTop: 3, flexShrink: 0 }}
            />
            <p className="muted" style={{ fontSize: 15, lineHeight: 1.55 }}>
              Your first dictation will land here.
            </p>
          </div>
        ) : (
          <div className="list">
            {recent.map((d, i) => {
              const fixes = d.fixes.slice(0, 2);
              return (
                <motion.div
                  key={d.id}
                  className="list-row"
                  role="button"
                  tabIndex={0}
                  initial={{ opacity: 0, y: 6 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={{
                    delay: 0.06 + i * 0.04,
                    duration: 0.3,
                    ease: EASE,
                  }}
                  onClick={goHistory}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      goHistory();
                    }
                  }}
                  style={{
                    alignItems: "flex-start",
                    padding: "22px 0",
                    cursor: "pointer",
                  }}
                >
                  <span className="app-dot" style={{ marginTop: 2 }}>
                    {appInitial(d.app)}
                  </span>

                  <div className="col grow" style={{ gap: 7, minWidth: 0 }}>
                    <div className="row between" style={{ gap: 16 }}>
                      <div
                        className="row gap-2"
                        style={{ minWidth: 0, overflow: "hidden" }}
                      >
                        <span
                          style={{
                            fontSize: 15,
                            fontWeight: 600,
                            color: "var(--text-strong)",
                            whiteSpace: "nowrap",
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                          }}
                        >
                          {d.app}
                        </span>
                        <span
                          style={{
                            fontSize: 14,
                            color: "var(--text-secondary)",
                            whiteSpace: "nowrap",
                            flexShrink: 0,
                          }}
                        >
                          {profileLabel(d.profile)}
                        </span>
                      </div>
                      <span
                        className="tnum"
                        style={{
                          fontSize: 13,
                          color: "var(--text-secondary)",
                          flexShrink: 0,
                        }}
                      >
                        {relTime(d.at)}
                      </span>
                    </div>

                    <p
                      style={{
                        fontFamily: "var(--font-sans)", fontSize: 15,
                        lineHeight: 1.42,
                        color: "var(--text-strong)",
                        display: "-webkit-box",
                        WebkitLineClamp: 2,
                        WebkitBoxOrient: "vertical",
                        overflow: "hidden",
                      }}
                    >
                      {d.final}
                    </p>

                    {fixes.length > 0 && (
                      <div
                        className="row wrap"
                        style={{ gap: 6, marginTop: 1 }}
                      >
                        {fixes.map((f) => (
                          <FixChip key={`${d.id}-${f.kind}-${f.label}`} fix={f} />
                        ))}
                      </div>
                    )}
                  </div>
                </motion.div>
              );
            })}
          </div>
        )}
      </section>

      <footer
        style={{
          marginTop: 52,
          paddingTop: 18,
          borderTop: "1px solid var(--line)",
          fontSize: 14,
          lineHeight: 1.5,
          color: "var(--text-secondary)",
        }}
      >
        Aethr Flow {settings.version} Â· Nothing is sent.
      </footer>
    </div>
  );
}
