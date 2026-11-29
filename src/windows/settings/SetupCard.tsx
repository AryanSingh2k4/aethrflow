import * as React from "react";
import { Check } from "lucide-react";

import { bridge } from "@/lib/api";
import type { PaneId } from "./SettingsWindow";

interface Step {
  label: string;
  done: boolean;
  pane: PaneId;
}

/**
 * The one piece of guidance in the app: three things worth doing first.
 * It disappears from the rail when all three are done.
 */
export function SetupCard({ onGo }: { onGo: (pane: PaneId) => void }) {
  const [state, setState] = React.useState<{
    whisper: boolean;
    words: boolean;
    dictations: boolean;
  } | null>(null);

  React.useEffect(() => {
    let alive = true;
    Promise.all([
      bridge.modelRuntime(),
      bridge.listTerms(),
      bridge.listDictations(),
    ])
      .then(([runtime, terms, history]) => {
        if (!alive) return;
        setState({
          whisper: runtime.whisper === true || runtime.engine !== "windows-speech",
          words: terms.length > 0,
          dictations: history.length > 0,
        });
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  if (!state) return null;

  const steps: Step[] = [
    { label: "Install Whisper", done: state.whisper, pane: "models" },
    { label: "Add a word", done: state.words, pane: "vocabulary" },
    { label: "First dictation", done: state.dictations, pane: "history" },
  ];
  const done = steps.filter((s) => s.done).length;
  if (done === steps.length) return null;

  return (
    <div className="setup-card">
      <div className="row between">
        <span className="setup-card__title">Set up Aethr</span>
        <span className="setup-card__count">
          {done}/{steps.length}
        </span>
      </div>

      <div className="setup-card__track" aria-hidden>
        <span
          className="setup-card__fill"
          style={{ width: `${(done / steps.length) * 100}%` }}
        />
      </div>

      <div className="col" style={{ gap: 2 }}>
        {steps.map((step) => (
          <button
            key={step.label}
            className="setup-card__step"
            data-done={step.done}
            onClick={() => onGo(step.pane)}
          >
            <span className="setup-card__dot" aria-hidden>
              {step.done && <Check size={11} strokeWidth={3} />}
            </span>
            <span>{step.label}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
