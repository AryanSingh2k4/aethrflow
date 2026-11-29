import * as React from "react";
import { Mic, Square, X } from "lucide-react";

import "./overlay.css";
import "@/components/ui/ui.css";
import { bridge } from "@/lib/api";
import { hotkeyLabel, pttLabel } from "@/lib/format";
import type { Hotkey } from "@/lib/types";

type Phase = "idle" | "listening" | "cleaning" | "done" | "blocked";

interface Token {
  text: string;
  removed: boolean;
  cut: boolean;
  gone: boolean;
}

const BAR_COUNT = 22;

const WIDTH: Record<Phase, number> = {
  idle: 250,
  listening: 320,
  cleaning: 380,
  done: 340,
  blocked: 420,
};

const PREVIEW_RAW = "um so the the meeting is at three thirty on friday";
const PREVIEW_FINAL = "The meeting is at 3:30 on Friday.";

const norm = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

function diffWords(raw: string, final: string): Token[] {
  const target = final.split(/\s+/).filter(Boolean);
  let j = 0;
  return raw
    .split(/\s+/)
    .filter(Boolean)
    .map((word) => {
      if (j < target.length && norm(word) === norm(target[j])) {
        j += 1;
        return { text: word, removed: false, cut: false, gone: false };
      }
      return { text: word, removed: true, cut: false, gone: false };
    });
}

export function OverlayWindow() {
  const [phase, setPhase] = React.useState<Phase>("idle");
  const [tokens, setTokens] = React.useState<Token[]>([]);
  const [final, setFinal] = React.useState("");
  const [message, setMessage] = React.useState("");
  const [settled, setSettled] = React.useState(false);
  const [hover, setHover] = React.useState(false);
  const [levels, setLevels] = React.useState<number[]>(() =>
    Array.from({ length: BAR_COUNT }, () => 0)
  );

  const [mode, setMode] = React.useState<"push-to-talk" | "toggle">("toggle");
  const [hotkey, setHotkey] = React.useState<Hotkey>({
    mods: ["ctrl", "shift"],
    key: "Space",
  });
  const [pttKey, setPttKey] = React.useState("CapsLock");

  const timers = React.useRef<number[]>([]);

  const clearTimers = React.useCallback(() => {
    timers.current.forEach((t) => window.clearTimeout(t));
    timers.current = [];
  }, []);

  const at = React.useCallback((ms: number, fn: () => void) => {
    timers.current.push(window.setTimeout(fn, ms));
  }, []);

  const hide = React.useCallback(() => {
    if (!bridge.isTauri) {
      setPhase("idle");
      return;
    }
    void bridge.hideOverlay();
  }, []);

  const pushLevel = React.useCallback((value: number) => {
    setLevels((prev) => {
      const next = prev.slice(1);
      next.push(Math.max(0, Math.min(1, value)));
      return next;
    });
  }, []);

  const readSettings = React.useCallback(() => {
    bridge
      .getSettings()
      .then((s) => {
        setMode(s.mode);
        setHotkey(s.hotkey);
        setPttKey(s.pttKey);
      })
      .catch(() => {});
  }, []);

  React.useEffect(() => {
    readSettings();
  }, [readSettings]);

  /* ---- real microphone level (~16 messages a second) ---- */
  React.useEffect(() => {
    if (!bridge.isTauri) return;
    let off: (() => void) | undefined;
    import("@tauri-apps/api/event")
      .then(({ listen }) =>
        listen<number>("aethr://level", (event) => pushLevel(event.payload))
      )
      .then((un) => {
        off = un;
      })
      .catch(() => {});
    return () => off?.();
  }, [pushLevel]);

  /* ---- preview only: a synthetic level so the bar is not dead ---- */
  React.useEffect(() => {
    if (bridge.isTauri || phase !== "listening") return;
    const id = window.setInterval(() => {
      pushLevel(0.25 + Math.random() * 0.55);
    }, 90);
    return () => window.clearInterval(id);
  }, [phase, pushLevel]);

  const play = React.useCallback(
    (raw: string, cleaned: string) => {
      clearTimers();
      setMessage("");
      setSettled(false);
      setFinal(cleaned);
      setTokens(diffWords(raw || cleaned, cleaned).slice(-8));
      setPhase("cleaning");

      at(420, () =>
        setTokens((prev) => prev.map((t) => (t.removed ? { ...t, cut: true } : t)))
      );
      at(780, () =>
        setTokens((prev) => prev.map((t) => (t.removed ? { ...t, gone: true } : t)))
      );
      at(1160, () => setPhase("done"));
      at(2060, () => setSettled(true));
      at(3900, () => {
        setPhase("idle");
        hide();
      });
    },
    [at, clearTimers, hide]
  );

  /* ---- pipeline events ---- */
  React.useEffect(() => {
    if (!bridge.isTauri) return;
    let offDictation: (() => void) | undefined;
    let offRaw: (() => void) | undefined;
    let offSettings: (() => void) | undefined;
    let cancelled = false;

    (async () => {
      const { listen } = await import("@tauri-apps/api/event");
      offRaw = await listen<string>("aethr://dictation-raw", (event) => {
        rawRef.current = event.payload;
      });
      offSettings = await listen("aethr://settings-changed", () => readSettings());

      offDictation = await bridge.onDictation((event) => {
        switch (event.phase) {
          case "recording":
            clearTimers();
            setLevels(Array.from({ length: BAR_COUNT }, () => 0));
            setPhase("listening");
            break;
          case "done":
            play(rawRef.current, event.text ?? "");
            break;
          case "error":
            setPhase("blocked");
            setMessage(event.message ?? "Something went wrong.");
            at(3800, () => {
              setPhase("idle");
              hide();
            });
            break;
          default:
            break;
        }
      });

      if (cancelled) {
        offDictation?.();
        offRaw?.();
        offSettings?.();
      }
    })();

    return () => {
      cancelled = true;
      offDictation?.();
      offRaw?.();
      offSettings?.();
    };
  }, [at, clearTimers, hide, play, readSettings]);

  const rawRef = React.useRef<string>("");

  const verb =
    mode === "push-to-talk"
      ? pttKey === "CapsLock"
        ? "Hold or double-tap"
        : "Hold"
      : "Press";
  const activeKey =
    mode === "push-to-talk" ? pttLabel(pttKey) : hotkeyLabel(hotkey);

  const finalWords = final.split(/\s+/).filter(Boolean);

  return (
    <div className="ov-root">
      <div className="ov-stack">
        <div
          className="ov-bar"
          style={{ width: WIDTH[phase] }}
          onMouseEnter={() => setHover(true)}
          onMouseLeave={() => setHover(false)}
        >
          {phase === "idle" && (
            <>
              <span className="ov-dot" />
              <span className="ov-hint">
                <strong>{verb}</strong>{" "}
                <span style={{ color: "var(--on-bar)", fontWeight: 560 }}>
                  {activeKey}
                </span>
              </span>
              <span style={{ flex: 1 }} />
              {hover && (
                <>
                  <button
                    className="ov-ctl"
                    title="Start dictation"
                    onClick={() => void bridge.startDictation()}
                  >
                    <Mic />
                  </button>
                  <button className="ov-ctl" title="Close" onClick={hide}>
                    <X />
                  </button>
                </>
              )}
            </>
          )}

          {phase === "listening" && (
            <>
              <span className="ov-dot" data-live="true" />
              <div className="ov-wave" aria-hidden>
                {levels.map((level, i) => (
                  <span
                    key={i}
                    className="ov-wave__bar"
                    style={{ height: 3 + level * 21 }}
                  />
                ))}
              </div>
              {hover ? (
                <>
                  <button
                    className="ov-ctl"
                    title="Stop"
                    onClick={() => void bridge.stopDictation()}
                  >
                    <Square />
                  </button>
                  <button className="ov-ctl" title="Close" onClick={hide}>
                    <X />
                  </button>
                </>
              ) : (
                <span className="ov-key">{activeKey}</span>
              )}
            </>
          )}

          {phase === "cleaning" && (
            <div className="ov-words">
              {tokens.map((token, i) => (
                <span
                  key={`${token.text}-${i}`}
                  className="ov-word"
                  data-cut={token.cut}
                  data-gone={token.gone}
                >
                  {token.text}
                </span>
              ))}
            </div>
          )}

          {phase === "done" && (
            <>
              <span className="ov-tick">
                <svg width="18" height="18" viewBox="0 0 20 20" aria-hidden>
                  <path d="M3.5 10.5l4.5 4.5 8.5-10" />
                </svg>
              </span>
              <div className="ov-final">
                {finalWords.map((word, i) => (
                  <span
                    key={`${word}-${i}`}
                    className="ov-word"
                    data-changed={!settled && /[\d$%:£€]/.test(word)}
                  >
                    {word}
                  </span>
                ))}
              </div>
            </>
          )}

          {phase === "blocked" && (
            <>
              <span className="ov-dot" />
              <span className="ov-blocked">{message}</span>
              <button className="ov-ctl" title="Close" onClick={hide}>
                <X />
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
