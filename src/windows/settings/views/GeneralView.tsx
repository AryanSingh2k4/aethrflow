import * as React from "react";
import { motion } from "framer-motion";
import { ShieldAlert } from "lucide-react";

import {
  Button,
  HotkeyKeys,
  Kbd,
  Segmented,
  SettingRow,
  Switch,
} from "@/components/ui";
import { useToast } from "@/components/ui/Toast";
import { bridge } from "@/lib/api";
import { hotkeyLabel } from "@/lib/format";
import type { HotkeyMod, MicDevice, Settings } from "@/lib/types";

const EASE: [number, number, number, number] = [0.22, 1, 0.36, 1];

const MOD_LABEL: Record<HotkeyMod, string> = {
  ctrl: "Ctrl",
  alt: "Alt",
  shift: "Shift",
  win: "Win",
};

const PTT_OPTIONS: ReadonlyArray<{ value: string; label: string }> = [
  { value: "RightCtrl", label: "Right Ctrl" },
  { value: "F8", label: "F8" },
  { value: "F9", label: "F9" },
  { value: "CapsLock", label: "Caps Lock" },
];

const KEY_FROM_CODE: Record<string, string> = {
  Space: "Space",
  Enter: "Enter",
  Tab: "Tab",
  Escape: "Escape",
  Backspace: "Backspace",
  CapsLock: "CapsLock",
  Insert: "Insert",
  Delete: "Delete",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
};

function isModifierCode(code: string): boolean {
  return /^(Control|Shift|Alt|Meta)(Left|Right)$/.test(code);
}

function modsFromEvent(event: KeyboardEvent): HotkeyMod[] {
  const mods: HotkeyMod[] = [];
  if (event.ctrlKey) mods.push("ctrl");
  if (event.altKey) mods.push("alt");
  if (event.shiftKey) mods.push("shift");
  if (event.metaKey) mods.push("win");
  return mods;
}

function keyFromCode(code: string): string | null {
  const named = KEY_FROM_CODE[code];
  if (named) return named;
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  return null;
}

function errorText(error: unknown, fallback: string): string {
  if (typeof error === "string" && error.trim()) return error;
  if (error instanceof Error && error.message.trim()) return error.message;
  return fallback;
}

/* The Settings type only knows "ink" | "paper" today. Light and System both
   map to paper until the type carries a real system option. */
type ThemeChoice = "light" | "dark" | "system";

const LEAD: React.CSSProperties = {
  marginTop: 10,
  fontSize: 16,
  lineHeight: 1.6,
  color: "var(--text-secondary)",
  maxWidth: 520,
};

const SECTION: React.CSSProperties = { marginTop: 48 };

const SECTION_TITLE: React.CSSProperties = {
  fontFamily: "var(--font-display)",
  fontSize: 22,
  fontWeight: 400,
  letterSpacing: "-0.01em",
  color: "var(--text-strong)",
  marginBottom: 2,
};

const QUIET: React.CSSProperties = {
  fontSize: 15,
  lineHeight: 1.6,
  color: "var(--text-secondary)",
};

/* A plain input meter: ten thin oxblood bars, quiet until you test. */
const BARS: readonly number[] = [
  0.32, 0.55, 0.8, 0.44, 0.68, 0.38, 0.74, 0.5, 0.62, 0.34,
];

function LevelMeter({ active }: { active: boolean }) {
  return (
    <span
      className="row"
      aria-hidden
      style={{
        gap: 3,
        height: 22,
        alignItems: "flex-end",
        flexShrink: 0,
      }}
    >
      {BARS.map((h, i) => (
        <motion.span
          key={i}
          initial={false}
          animate={
            active ? { scaleY: [h, Math.min(1, h + 0.42)] } : { scaleY: h }
          }
          transition={
            active
              ? {
                  duration: 0.3 + (i % 4) * 0.02,
                  repeat: Infinity,
                  repeatType: "reverse",
                  ease: "easeOut",
                  delay: i * 0.025,
                }
              : { duration: 0.28, ease: EASE }
          }
          style={{
            width: 3,
            height: 22,
            borderRadius: 2,
            background: "var(--oxblood)",
            opacity: 0.4,
            transformOrigin: "bottom",
          }}
        />
      ))}
    </span>
  );
}

function Loading() {
  return (
    <>
      <h1 className="h1">How Aethr listens</h1>
      <p style={LEAD}>
        One key starts it, and the words appear where your cursor is.
      </p>
      <div
        className="col"
        aria-hidden
        style={{ marginTop: 44, gap: 24 }}
      >
        {[0, 1, 2, 3].map((i) => (
          <span
            key={i}
            style={{
              height: 14,
              width: `${86 - i * 12}%`,
              borderRadius: 6,
              background: "var(--ink-750)",
            }}
          />
        ))}
      </div>
    </>
  );
}

export function GeneralView() {
  const toast = useToast();
  const [settings, setSettings] = React.useState<Settings | null>(null);
  const [mics, setMics] = React.useState<MicDevice[]>([]);
  const [micId, setMicId] = React.useState<string | null>(null);
  const [themeChoice, setThemeChoice] =
    React.useState<ThemeChoice>("light");
  const [testing, setTesting] = React.useState(false);
  const [micReport, setMicReport] = React.useState<string | null>(null);
  const [capturing, setCapturing] = React.useState(false);
  const [captureMods, setCaptureMods] = React.useState<HotkeyMod[]>([]);
  const [captureKey, setCaptureKey] = React.useState<string | null>(null);
  const [captureHint, setCaptureHint] = React.useState<string | null>(null);
  const [captureError, setCaptureError] = React.useState<string | null>(null);
  const [savingHotkey, setSavingHotkey] = React.useState(false);
  const savingHotkeyRef = React.useRef(false);

  React.useEffect(() => {
    let alive = true;
    Promise.all([bridge.getSettings(), bridge.listMics()])
      .then(([s, devices]) => {
        if (!alive) return;
        setSettings(s);
        setMics(devices);
        setMicId(s.micId || (devices.find((d) => d.isDefault) ?? devices[0])?.id || "");
        setThemeChoice(s.theme === "ink" ? "dark" : "light");
      })
      .catch(() => {
        if (alive) toast("Aethr couldn't load these settings.", "info");
      });
    return () => {
      alive = false;
    };
  }, [toast]);

  React.useEffect(() => {
    if (!testing) return;
    const timer = window.setTimeout(() => setTesting(false), 4000);
    return () => window.clearTimeout(timer);
  }, [testing]);

  const update = (patch: Partial<Settings>) => {
    setSettings((prev) => (prev ? { ...prev, ...patch } : prev));
    void bridge.saveSettings(patch).catch(() => {
      toast("Couldn't save that change.", "info");
      void bridge.getSettings().then(setSettings).catch(() => {});
    });
  };

  const chooseTheme = (choice: ThemeChoice) => {
    setThemeChoice(choice);
    // The Settings type still only knows "ink" | "paper".
    // TODO: system — read prefers-color-scheme once the type carries it.
    const next: Settings["theme"] = choice === "dark" ? "ink" : "paper";
    update({ theme: next });
    void bridge.setTheme(next);
  };

  const cancelCapture = React.useCallback(() => {
    setCapturing(false);
    setCaptureMods([]);
    setCaptureKey(null);
    setCaptureHint(null);
    setCaptureError(null);
  }, []);

  const beginCapture = () => {
    setCaptureMods([]);
    setCaptureKey(null);
    setCaptureHint(null);
    setCaptureError(null);
    setCapturing(true);
  };

  const commitHotkey = React.useCallback(
    async (mods: HotkeyMod[], key: string) => {
      if (savingHotkeyRef.current) return;
      savingHotkeyRef.current = true;
      setSavingHotkey(true);
      try {
        const saved = await bridge.saveSettings({ hotkey: { mods, key } });
        setSettings(saved);
        setCapturing(false);
        setCaptureMods([]);
        setCaptureKey(null);
        setCaptureHint(null);
        setCaptureError(null);
        toast(`Aethr now listens for ${hotkeyLabel({ mods, key })}`);
      } catch (error) {
        setCaptureError(
          errorText(error, "Aethr couldn't save that shortcut.")
        );
      } finally {
        savingHotkeyRef.current = false;
        setSavingHotkey(false);
      }
    },
    [toast]
  );

  React.useEffect(() => {
    if (!capturing) return;

    const onKeyDown = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();

      if (savingHotkeyRef.current) return;
      if (event.code === "Escape") {
        cancelCapture();
        return;
      }
      if (event.repeat) return;

      const mods = modsFromEvent(event);

      if (isModifierCode(event.code)) {
        setCaptureMods(mods);
        setCaptureHint(null);
        return;
      }

      const key = keyFromCode(event.code);
      if (!key) {
        setCaptureHint("That key can't be used. Try another.");
        return;
      }

      setCaptureMods(mods);
      setCaptureKey(key);

      if (mods.length === 0) {
        setCaptureError(null);
        setCaptureHint("Add Ctrl, Alt, or Shift");
        return;
      }

      setCaptureHint(null);
      setCaptureError(null);
      void commitHotkey(mods, key);
    };

    const onKeyUp = (event: KeyboardEvent) => {
      if (!isModifierCode(event.code)) return;
      event.preventDefault();
      event.stopPropagation();
      setCaptureMods(modsFromEvent(event));
    };

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
    };
  }, [capturing, cancelCapture, commitHotkey]);

  const choosePtt = async (value: string, label: string) => {
    try {
      const saved = await bridge.saveSettings({ pttKey: value });
      setSettings(saved);
      toast(`Hold ${label} to dictate.`);
    } catch (error) {
      toast(
        errorText(error, "Aethr couldn't save that push-to-talk key."),
        "info"
      );
    }
  };

  if (!settings) return <Loading />;

  const modeDesc =
    settings.mode === "push-to-talk"
      ? "Hold, double-tap or tap the trigger key."
      : "Tap to start, tap again to stop. Better for long thoughts.";

  return (
    <>
      <h1 className="h1">How Aethr listens</h1>
      <p style={LEAD}>
        One key starts it, and the words appear where your cursor is.
      </p>

      {/* ---------------- Speaking ---------------- */}
      <section style={SECTION}>
        <h2 style={SECTION_TITLE}>Speaking</h2>

        <SettingRow title="Activation mode" desc={modeDesc}>
          <div
            className="col"
            style={{ alignItems: "flex-end", gap: 8 }}
          >
            <Segmented
              value={settings.mode}
              ariaLabel="Activation mode"
              options={[
                { value: "push-to-talk", label: "Push-to-talk" },
                { value: "toggle", label: "Toggle" },
              ]}
              onChange={(mode) => update({ mode })}
            />
            <span
              aria-live="polite"
              style={{
                fontSize: 15,
                lineHeight: 1.5,
                color: "var(--text-secondary)",
                textAlign: "right",
                maxWidth: 320,
              }}
            >
              {settings.mode === "push-to-talk"
                ? "Hold the push-to-talk key; release to finish."
                : "Press the shortcut once to start, again to stop."}
            </span>
          </div>
        </SettingRow>

        <div
          className="setting-row"
          style={{ opacity: settings.mode === "push-to-talk" ? 0.55 : 1 }}
        >
          <div className="setting-row__text">
            <span className="setting-row__title">Shortcut</span>
            <span className="setting-row__desc">
              Works wherever Aethr can type.
            </span>
            {settings.mode === "push-to-talk" && (
              <span
                className="setting-row__desc"
                style={{ color: "var(--text-tertiary)" }}
              >
                Only used in toggle mode.
              </span>
            )}
          </div>

          {capturing ? (
            <div
              className="col"
              style={{
                alignItems: "flex-end",
                gap: 6,
                flexShrink: 0,
                maxWidth: 380,
              }}
            >
              <div
                className="row wrap"
                style={{ gap: 8, justifyContent: "flex-end" }}
              >
                <span
                  style={{
                    fontSize: 15,
                    color: "var(--text-secondary)",
                  }}
                >
                  Press the new shortcut...
                </span>
                {(captureMods.length > 0 || captureKey) && (
                  <span className="row" style={{ gap: 3 }} aria-hidden>
                    {captureMods.map((mod) => (
                      <Kbd key={mod}>{MOD_LABEL[mod]}</Kbd>
                    ))}
                    {captureKey && <Kbd>{captureKey}</Kbd>}
                  </span>
                )}
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  disabled={savingHotkey}
                  onClick={cancelCapture}
                >
                  Cancel
                </Button>
              </div>
              {captureHint && (
                <span
                  aria-live="polite"
                  style={{
                    fontSize: 15,
                    lineHeight: 1.5,
                    color: "var(--text-tertiary)",
                    textAlign: "right",
                  }}
                >
                  {captureHint}
                </span>
              )}
              {captureError && (
                <span
                  role="alert"
                  style={{
                    fontSize: 15,
                    lineHeight: 1.5,
                    color: "var(--oxblood)",
                    textAlign: "right",
                    maxWidth: 360,
                  }}
                >
                  {captureError}
                </span>
              )}
            </div>
          ) : (
            <div className="row gap-3" style={{ flexShrink: 0 }}>
              <HotkeyKeys hotkey={settings.hotkey} />
              <Button
                type="button"
                variant="ghost"
                size="sm"
                onClick={beginCapture}
              >
                Change
              </Button>
            </div>
          )}
        </div>

        <div
          className="setting-row"
          style={{ opacity: settings.mode === "toggle" ? 0.55 : 1 }}
        >
          <div className="setting-row__text">
            <span className="setting-row__title">Push-to-talk key</span>
            <span className="setting-row__desc">
              Hold to talk, double-tap for hands-free, tap to stop. Never a typing key.
            </span>
            {settings.mode === "toggle" && (
              <span
                className="setting-row__desc"
                style={{ color: "var(--text-tertiary)" }}
              >
                Only used in push-to-talk mode.
              </span>
            )}
          </div>
          <div
            className="col"
            style={{
              alignItems: "flex-end",
              gap: 8,
              flexShrink: 0,
              maxWidth: 380,
            }}
          >
            <div
              className="row wrap"
              style={{ gap: 6, justifyContent: "flex-end" }}
            >
              {PTT_OPTIONS.map((option) => {
                const selected = settings.pttKey === option.value;
                return (
                  <button
                    key={option.value}
                    type="button"
                    className="chip"
                    aria-pressed={selected}
                    onClick={() => void choosePtt(option.value, option.label)}
                    style={
                      selected
                        ? {
                            borderColor: "var(--oxblood)",
                            color: "var(--oxblood)",
                          }
                        : undefined
                    }
                  >
                    {option.label}
                  </button>
                );
              })}
            </div>
            <span
              style={{
                fontSize: 15,
                lineHeight: 1.5,
                color: "var(--text-secondary)",
                textAlign: "right",
              }}
            >
              No Right Ctrl key on your keyboard? Pick F8.
            </span>
          </div>
        </div>
      </section>

      {/* ---------------- Behaviour ---------------- */}
      <section style={SECTION}>
        <h2 style={SECTION_TITLE}>Behaviour</h2>

        <SettingRow
          title="Launch at login"
          desc="Start Aethr quietly when Windows starts."
        >
          <Switch
            on={settings.launchAtLogin}
            label="Launch at login"
            onChange={(launchAtLogin) => update({ launchAtLogin })}
          />
        </SettingRow>

        <SettingRow
          title="Play a sound when recording stops"
          desc="A soft cue so you know it heard you."
        >
          <Switch
            on={settings.sound}
            label="Play a sound when recording stops"
            onChange={(sound) => update({ sound })}
          />
        </SettingRow>

        <SettingRow
          title="Auto-learn words from corrections"
          desc="Fix a name once and Aethr remembers it."
        >
          <Switch
            on={settings.autoDictionary}
            label="Auto-learn words from corrections"
            onChange={(autoDictionary) => update({ autoDictionary })}
          />
        </SettingRow>

        <div className="setting-row">
          <div className="setting-row__text">
            <span className="setting-row__title">Insert text</span>
          </div>
          <div
            className="col"
            style={{ alignItems: "flex-end", gap: 8, flexShrink: 0 }}
          >
            <Segmented
              value={settings.injection}
              ariaLabel="How Aethr inserts text"
              options={[
                { value: "type", label: "Type into app" },
                { value: "paste", label: "Paste via clipboard" },
              ]}
              onChange={(injection) => update({ injection })}
            />
            <span
              style={{
                fontSize: 14,
                lineHeight: 1.5,
                color: "var(--text-secondary)",
                textAlign: "right",
                maxWidth: 320,
              }}
            >
              Typing works almost everywhere. Paste is the fallback for
              stubborn apps.
            </span>
          </div>
        </div>
      </section>

      {/* ---------------- Microphone ---------------- */}
      <section style={SECTION}>
        <h2 style={SECTION_TITLE}>Microphone</h2>

        {mics.length === 0 ? (
          <p style={{ ...QUIET, marginTop: 18 }}>
            No microphones found. Plug one in and reopen this window.
          </p>
        ) : (
          <div className="list" style={{ marginTop: 6 }}>
            {mics.map((device) => {
              const selected = device.id === micId;
              return (
                <button
                  key={device.id}
                  type="button"
                  className="list-row"
                  aria-pressed={selected}
                  onClick={() => {
                    setMicId(device.id);
                    void bridge.saveSettings({ micId: device.id }).catch(() => {});
                  }}
                  style={{
                    width: "100%",
                    textAlign: "left",
                    background: "transparent",
                  }}
                >
                  <span
                    className="grow"
                    style={{
                      minWidth: 0,
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                      fontSize: 15,
                      fontWeight: selected ? 600 : 400,
                      color: selected
                        ? "var(--text-strong)"
                        : "var(--text-secondary)",
                    }}
                  >
                    {device.name}
                  </span>

                  {device.isDefault && (
                    <span
                      style={{
                        fontSize: 14,
                        color: "var(--text-tertiary)",
                        flexShrink: 0,
                      }}
                    >
                      Default
                    </span>
                  )}

                  <span
                    aria-hidden
                    style={{
                      width: 16,
                      display: "grid",
                      placeItems: "center",
                      flexShrink: 0,
                    }}
                  >
                    {selected && (
                      <span
                        style={{
                          width: 8,
                          height: 8,
                          borderRadius: "50%",
                          background: "var(--oxblood)",
                        }}
                      />
                    )}
                  </span>
                </button>
              );
            })}

            <div
              className="list-row"
              style={{ justifyContent: "space-between", gap: 14 }}
            >
              <div className="row gap-3" style={{ minWidth: 0 }}>
                <span className="setting-row__title">Input level</span>
                <LevelMeter active={testing} />
              </div>
              <Button
                type="button"
                variant="ghost"
                size="sm"
                disabled={testing}
                onClick={async () => {
                  setTesting(true);
                  setMicReport(null);
                  try {
                    const result = await bridge.testMic(micId ?? "");
                    setMicReport(
                      result.silent
                        ? "Silent — check Windows microphone privacy, or pick another device."
                        : `Heard you at ${Math.round(result.dbfs)} dBFS (${result.device}).`
                    );
                  } catch (error) {
                    setMicReport(
                      error instanceof Error
                        ? error.message
                        : "The microphone could not be opened."
                    );
                  } finally {
                    setTesting(false);
                  }
                }}
              >
                {testing ? "Listening…" : "Test"}
              </Button>
            </div>
            {micReport && (
              <p
                className="muted"
                style={{ fontSize: 13, margin: "2px 0 8px", lineHeight: 1.5 }}
              >
                {micReport}
              </p>
            )}
          </div>
        )}
      </section>

      {/* ---------------- Appearance ---------------- */}
      <section style={SECTION}>
        <h2 style={SECTION_TITLE}>Appearance</h2>

        <SettingRow
          title="Theme"
          desc="Sets the theme across every Aethr window."
        >
          <Segmented
            value={themeChoice}
            ariaLabel="Theme"
            options={[
              { value: "light", label: "Light" },
              { value: "dark", label: "Dark" },
              { value: "system", label: "System" },
            ]}
            onChange={chooseTheme}
          />
        </SettingRow>
      </section>

      <div className="hint-bar" style={{ marginTop: 48 }}>
        <ShieldAlert />
        <span>
          Aethr can&rsquo;t type into admin windows. Windows blocks input into
          elevated apps — the bar says so when it happens.
        </span>
      </div>
    </>
  );
}
