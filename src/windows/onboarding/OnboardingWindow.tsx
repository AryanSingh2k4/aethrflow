import * as React from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import type { Variants } from "framer-motion";
import { Check, ChevronLeft, Mic, ShieldAlert } from "lucide-react";

import "./onboarding.css";
import { Logo } from "@/components/brand/Logo";
import { Button, HotkeyKeys, Kbd } from "@/components/ui";
import { useToast } from "@/components/ui/Toast";
import { bridge } from "@/lib/api";
import type { Hotkey, MicDevice, Settings } from "@/lib/types";

type Step = 1 | 2 | 3;
type KeyChoice = "ptt" | "toggle";
type TestState = "idle" | "testing" | "done";
type Rating = "right" | "quiet" | null;

const EASE = [0.22, 1, 0.36, 1] as const;

// Display-only: push-to-talk is a single physical key, never a modifier combo.
const PTT_KEY = "RightCtrl";
const PTT_LABEL: Hotkey = { mods: [], key: "Right Ctrl" };
const TOGGLE_HOTKEY: Hotkey = { mods: ["ctrl", "shift"], key: "Space" };

/** Keys that make a good hold-to-talk trigger: never a typing key. */
const PTT_OPTIONS = [
  { value: "RightCtrl", label: "Right Ctrl" },
  { value: "F8", label: "F8" },
  { value: "CapsLock", label: "Caps Lock" },
] as const;

const BAR_HEIGHTS = [13, 19, 27, 33, 22, 36, 30, 20, 28, 34, 24, 16];

async function closeOnboarding() {
  if (bridge.isTauri) {
    try {
      await bridge.completeOnboarding();
      return;
    } catch {
      /* fall through to the preview route */
    }
  }
  window.location.hash = "#/home";
}

export function OnboardingWindow() {
  const toast = useToast();
  const reduceMotion = useReducedMotion();

  const [step, setStep] = React.useState<Step>(1);
  const [direction, setDirection] = React.useState(1);
  const [mics, setMics] = React.useState<MicDevice[]>([]);
  const [micId, setMicId] = React.useState("");
  const [testState, setTestState] = React.useState<TestState>("idle");
  const [testResult, setTestResult] = React.useState<{
    dbfs: number;
    device: string;
    silent: boolean;
  } | null>(null);
  const [rating, setRating] = React.useState<Rating>(null);
  const [keyChoice, setKeyChoice] = React.useState<KeyChoice>("ptt");
  const [pttKey, setPttKey] = React.useState<string>(PTT_KEY);
  const [hotkey, setHotkey] = React.useState<Hotkey>(TOGGLE_HOTKEY);
  const [mode, setMode] = React.useState<Settings["mode"]>("push-to-talk");
  const [finishing, setFinishing] = React.useState(false);

  const testTimer = React.useRef<number | null>(null);
  const stageRef = React.useRef<HTMLElement | null>(null);

  React.useEffect(() => {
    let alive = true;
    bridge
      .listMics()
      .then((list) => {
        if (!alive) return;
        setMics(list);
        const preferred = list.find((m) => m.isDefault) ?? list[0];
        if (preferred) setMicId(preferred.id);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  React.useEffect(
    () => () => {
      if (testTimer.current !== null) window.clearTimeout(testTimer.current);
    },
    []
  );

  const go = React.useCallback((next: Step, dir: number) => {
    setDirection(dir);
    setStep(next);
  }, []);

  const selectMic = (id: string) => {
    setMicId(id);
    setTestState("idle");
    setRating(null);
    if (testTimer.current !== null) {
      window.clearTimeout(testTimer.current);
      testTimer.current = null;
    }
  };

  const testMic = async () => {
    if (testState === "testing") return;
    setRating(null);
    setTestState("testing");
    try {
      // Real capture, real level. The old version was a timer that always
      // reported "heard clearly", so it could not reveal a blocked mic.
      const result = await bridge.testMic(micId || undefined);
      setTestResult(result);
    } catch {
      setTestResult(null);
    } finally {
      setTestState("done");
    }
  };

  // The sample transcript adds height below the mic list. Bring the result
  // and the Continue button into view instead of making the user hunt for them.
  React.useEffect(() => {
    if (testState !== "done") return;
    const stage = stageRef.current;
    if (!stage) return;
    const t = window.setTimeout(() => {
      stage.scrollTo({
        top: stage.scrollHeight,
        behavior: reduceMotion ? "auto" : "smooth",
      });
    }, 80);
    return () => window.clearTimeout(t);
  }, [testState, reduceMotion]);

  const rate = (value: Exclude<Rating, null>) => {
    setRating(value);
    if (value === "right") toast("Good — Aethr will use this level.");
    else toast("Try moving closer, then test again.", "info");
  };

  const chooseKey = (choice: KeyChoice) => {
    setKeyChoice(choice);
    const nextMode: Settings["mode"] =
      choice === "ptt" ? "push-to-talk" : "toggle";
    setMode(nextMode);
    // The toggle shortcut stays a real, registerable combination in both modes;
    // push-to-talk uses its own single key.
    setHotkey(TOGGLE_HOTKEY);
    void bridge
      .saveSettings({ hotkey: TOGGLE_HOTKEY, mode: nextMode, pttKey })
      .catch(() => {});
  };

  const choosePttKey = (value: string) => {
    setPttKey(value);
    void bridge.saveSettings({ pttKey: value }).catch(() => {});
  };

  const finish = async () => {
    if (finishing) return;
    setFinishing(true);
    try {
      await bridge.saveSettings({
        hotkey: TOGGLE_HOTKEY,
        mode,
        pttKey,
        micId,
      });
      toast(
        mode === "push-to-talk"
          ? "You’re set. Hold the key and speak."
          : "You’re set. Press the key and speak."
      );
    } catch {
      toast("Saved on this machine. You can change it in Settings.", "info");
    }
    await closeOnboarding();
    setFinishing(false);
  };

  const skip = async () => {
    toast("You can finish setup any time in Settings.");
    await closeOnboarding();
  };

  const slideVariants: Variants = React.useMemo(
    () => ({
      enter: (dir: number) => ({
        x: reduceMotion ? 0 : dir >= 0 ? 24 : -24,
        opacity: 0,
      }),
      center: { x: 0, opacity: 1 },
      exit: (dir: number) => ({
        x: reduceMotion ? 0 : dir >= 0 ? -24 : 24,
        opacity: 0,
      }),
    }),
    [reduceMotion]
  );

  return (
    <div className="ob-root">
      <header className="ob-head">
        <div
          className="ob-progress"
          role="progressbar"
          aria-label="Setup progress"
          aria-valuemin={1}
          aria-valuemax={3}
          aria-valuenow={step}
          aria-valuetext={`Step ${step} of 3`}
        >
          {([1, 2, 3] as Step[]).map((n) => (
            <span
              key={n}
              className="ob-progress__seg"
              data-on={n <= step}
              aria-hidden
            >
              <span className="ob-progress__fill" />
            </span>
          ))}
        </div>
        <button
          type="button"
          className="ob-skip"
          onClick={() => void skip()}
        >
          Skip
        </button>
      </header>

      <main className="ob-stage" ref={stageRef}>
        <AnimatePresence mode="wait" custom={direction} initial={false}>
          <motion.div
            key={step}
            custom={direction}
            variants={slideVariants}
            initial="enter"
            animate="center"
            exit="exit"
            transition={{ duration: 0.28, ease: EASE }}
            className={
              step === 1 ? "ob-step ob-step--welcome" : "ob-step"
            }
          >
            {step === 1 && (
              <>
                <div className="ob-logo">
                  <Logo size={40} />
                </div>
                <h1 className="ob-title ob-title--hero">
                  Don’t type.
                  <br />
                  <em>Just speak.</em>
                </h1>
                <p className="ob-lede">
                  Hold a key, talk normally, and the words appear where your
                  cursor is — nothing is uploaded.
                </p>

                <div className="ob-actions">
                  <Button
                    variant="primary"
                    size="lg"
                    onClick={() => go(2, 1)}
                  >
                    Get started
                  </Button>
                </div>
                <span className="ob-fine">
                  Three short steps. About a minute.
                </span>
              </>
            )}

            {step === 2 && (
              <>
                <h2 className="ob-title">Let’s check your mic.</h2>
                <p className="ob-lede">
                  Pick the one you actually talk into. Aethr listens only while
                  you’re dictating.
                </p>

                <div className="ob-mics">
                  {mics.map((m) => {
                    const active = m.id === micId;
                    return (
                      <button
                        key={m.id}
                        type="button"
                        className="list-row ob-mic"
                        data-active={active}
                        aria-pressed={active}
                        onClick={() => selectMic(m.id)}
                      >
                        <span className="ob-mic__text">
                          <span className="ob-mic__name">{m.name}</span>
                          <span className="ob-mic__meta">
                            {m.isDefault ? "System default" : "Connected"}
                          </span>
                        </span>
                        <span className="ob-radio" data-on={active} aria-hidden />
                      </button>
                    );
                  })}
                </div>

                {mics.length === 0 && (
                  <div className="ob-note">
                    <Mic size={15} />
                    <span>
                      No microphone found. You can pick one later in General.
                    </span>
                  </div>
                )}

                {testState === "done" ? (
                  <motion.div
                    key="sample"
                    initial={{ opacity: 0, y: reduceMotion ? 0 : 6 }}
                    animate={{ opacity: 1, y: 0 }}
                    transition={{ duration: 0.28, ease: EASE }}
                  >
                    <div className="ob-sample">
                      <div className="ob-sample__head">
                        <div>
                          <p className="ob-sample__text">
                            {testResult?.silent
                              ? "We didn’t hear anything."
                              : "We heard you."}
                          </p>
                          <p className="ob-sample__meta">
                            {testResult?.silent
                              ? "Silent — check Windows Settings › Privacy › Microphone."
                              : testResult
                                ? `${Math.round(testResult.dbfs)} dBFS · ${testResult.device}`
                                : "The microphone could not be opened."}
                          </p>
                        </div>
                        <button
                          type="button"
                          className="ob-rate"
                          onClick={testMic}
                        >
                          Test again
                        </button>
                      </div>
                      {!testResult?.silent && (
                        <div className="ob-sample__row">
                        <span className="ob-sample__ask">
                          Does that sound right?
                        </span>
                        <button
                          type="button"
                          className="ob-rate"
                          data-on={rating === "right"}
                          aria-pressed={rating === "right"}
                          onClick={() => rate("right")}
                        >
                          Sounds right
                        </button>
                        <button
                          type="button"
                          className="ob-rate"
                          data-on={rating === "quiet"}
                          aria-pressed={rating === "quiet"}
                          onClick={() => rate("quiet")}
                        >
                          Too quiet
                        </button>
                      </div>
                      )}
                      </div>
                  </motion.div>
                ) : (
                  <>
                    <div
                      className="ob-meter"
                      data-testing={testState === "testing"}
                      aria-hidden
                    >
                      {BAR_HEIGHTS.map((h, i) => (
                        <span
                          key={i}
                          className="ob-meter__bar"
                          style={{
                            height: h,
                            animationDelay: `${i * 0.06}s`,
                            animationDuration: `${0.9 + (i % 4) * 0.08}s`,
                          }}
                        />
                      ))}
                    </div>

                    <div className="ob-test">
                      <p className="ob-test__prompt">
                        Say anything — try{" "}
                        <em>“testing, one two three”</em>
                      </p>
                      <Button
                        variant="ghost"
                        onClick={testMic}
                        disabled={testState === "testing" || mics.length === 0}
                      >
                        {testState === "testing" ? "Listening" : "Test my mic"}
                      </Button>
                    </div>
                  </>
                )}

                <div className="ob-actions">
                  <Button
                    variant="ghost"
                    onClick={() => go(1, -1)}
                    style={{ flexShrink: 0 }}
                  >
                    <ChevronLeft />
                    Back
                  </Button>
                  <Button
                    variant="primary"
                    size="lg"
                    onClick={() => go(3, 1)}
                  >
                    Continue
                  </Button>
                </div>
              </>
            )}

            {step === 3 && (
              <>
                <h2 className="ob-title">Pick your key.</h2>
                <p className="ob-lede">
                  One key for every app. You can change it later in Settings.
                </p>

                <div className="ob-keys">
                  <button
                    type="button"
                    className="ob-key"
                    data-active={keyChoice === "ptt"}
                    aria-pressed={keyChoice === "ptt"}
                    onClick={() => chooseKey("ptt")}
                  >
                    <span className="ob-key__top">
                      <span className="ob-key__combo">
                        <Kbd>
                          {PTT_OPTIONS.find((o) => o.value === pttKey)?.label ??
                            "Right Ctrl"}
                        </Kbd>
                        <span className="ob-key__dash">—</span>
                        <span className="ob-key__label">Push to talk</span>
                      </span>
                      <span className="ob-key__check" aria-hidden>
                        {keyChoice === "ptt" && (
                          <Check size={16} strokeWidth={2.5} />
                        )}
                      </span>
                    </span>
                    <span className="ob-key__mode">
                      Hold the key while you speak. Release, and the text
                      appears.
                    </span>
                    {keyChoice === "ptt" && (
                      <span
                        className="row gap-2 wrap"
                        style={{ marginTop: 10 }}
                      >
                        {PTT_OPTIONS.map((option) => (
                          <button
                            key={option.value}
                            type="button"
                            className="chip"
                            onClick={(event) => {
                              event.stopPropagation();
                              choosePttKey(option.value);
                            }}
                            style={
                              option.value === pttKey
                                ? {
                                    borderColor: "var(--oxblood)",
                                    color: "var(--oxblood)",
                                  }
                                : undefined
                            }
                          >
                            {option.label}
                          </button>
                        ))}
                      </span>
                    )}
                  </button>

                  <button
                    type="button"
                    className="ob-key"
                    data-active={keyChoice === "toggle"}
                    aria-pressed={keyChoice === "toggle"}
                    onClick={() => chooseKey("toggle")}
                  >
                    <span className="ob-key__top">
                      <span className="ob-key__combo">
                        <HotkeyKeys hotkey={TOGGLE_HOTKEY} />
                        <span className="ob-key__dash">—</span>
                        <span className="ob-key__label">Toggle</span>
                      </span>
                      <span className="ob-key__check" aria-hidden>
                        {keyChoice === "toggle" && (
                          <Check size={16} strokeWidth={2.5} />
                        )}
                      </span>
                    </span>
                    <span className="ob-key__mode">
                      Press Ctrl + Shift + Space to start, and again to stop.
                    </span>
                  </button>
                </div>

                <div className="ob-note">
                  <ShieldAlert size={15} />
                  <span>
                    Aethr can’t hear you in elevated windows like Task Manager —
                    Windows blocks input there.
                  </span>
                </div>

                <div className="ob-actions">
                  <Button
                    variant="ghost"
                    onClick={() => go(2, -1)}
                    disabled={finishing}
                    style={{ flexShrink: 0 }}
                  >
                    <ChevronLeft />
                    Back
                  </Button>
                  <Button
                    variant="primary"
                    size="lg"
                    onClick={() => void finish()}
                    disabled={finishing}
                  >
                    Start using Aethr
                  </Button>
                </div>
              </>
            )}
          </motion.div>
        </AnimatePresence>
      </main>
    </div>
  );
}
