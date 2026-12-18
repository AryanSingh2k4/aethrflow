import * as React from "react";
import { ChevronDown, ShieldAlert } from "lucide-react";

import { Button, Kbd, Segmented, SettingRow, Switch } from "@/components/ui";
import { useToast } from "@/components/ui/Toast";
import { bridge } from "@/lib/api";
import type { MicDevice, Settings } from "@/lib/types";

const RETENTION_OPTIONS = [
  { value: "7", label: "7 days" },
  { value: "30", label: "30 days" },
  { value: "90", label: "90 days" },
  { value: "0", label: "Forever" },
] as const;

const OPTION_STYLE: React.CSSProperties = {
  background: "var(--linen)",
  color: "var(--ink)",
};

/* The Settings type carries "ink" | "paper" | "system"; the UI speaks in
   light/dark words, with System resolved through prefers-color-scheme. */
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
const BAR_VARIATION: readonly number[] = [
  0.32, 0.55, 0.8, 0.44, 0.68, 0.38, 0.74, 0.5, 0.62, 0.34,
];

function LevelMeter({ level, active }: { level: number; active: boolean }) {
  const value = Math.max(0, Math.min(1, level));
  const resting = 0.12;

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
      {BAR_VARIATION.map((bias, i) => {
        const height = active
          ? Math.max(resting, Math.min(1, value * bias * 1.6))
          : resting;
        return (
          <span
            key={i}
            style={{
              width: 3,
              height: 22,
              borderRadius: 2,
              background: "var(--oxblood)",
              opacity: 0.4,
              transformOrigin: "bottom",
              transform: `scaleY(${height})`,
              transition: "transform 80ms linear",
            }}
          />
        );
      })}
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

/* Native select, dressed as a quiet bordered control, for history retention. */
function RetentionSelect({
  value,
  onChange,
}: {
  value: Settings["retentionDays"];
  onChange: (next: Settings["retentionDays"]) => void;
}) {
  const [focused, setFocused] = React.useState(false);

  return (
    <span style={{ position: "relative", flexShrink: 0 }}>
      <select
        aria-label="Keep history for"
        value={String(value)}
        onChange={(e) =>
          onChange(Number(e.target.value) as Settings["retentionDays"])
        }
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        style={{
          appearance: "none",
          WebkitAppearance: "none",
          height: 34,
          padding: "0 28px 0 12px",
          borderRadius: 12,
          background: "transparent",
          border: `1px solid ${
            focused ? "var(--line-strong)" : "var(--line)"
          }`,
          color: "var(--text-primary)",
          fontSize: 14,
          fontWeight: 500,
          lineHeight: 1,
          cursor: "pointer",
          outline: "none",
          transition: "border-color 220ms var(--ease-out)",
        }}
      >
        {RETENTION_OPTIONS.map((option) => (
          <option key={option.value} value={option.value} style={OPTION_STYLE}>
            {option.label}
          </option>
        ))}
      </select>

      <ChevronDown
        size={14}
        aria-hidden
        style={{
          position: "absolute",
          right: 10,
          top: "50%",
          transform: "translateY(-50%)",
          color: "var(--text-tertiary)",
          pointerEvents: "none",
        }}
      />
    </span>
  );
}

export function GeneralView() {
  const toast = useToast();
  const [settings, setSettings] = React.useState<Settings | null>(null);
  const [mics, setMics] = React.useState<MicDevice[]>([]);
  const [micId, setMicId] = React.useState<string | null>(null);
  const [themeChoice, setThemeChoice] =
    React.useState<ThemeChoice>("dark");
  const [testing, setTesting] = React.useState(false);
  const [micReport, setMicReport] = React.useState<string | null>(null);
  const [micLevel, setMicLevel] = React.useState(0);

  React.useEffect(() => {
    let alive = true;
    Promise.all([bridge.getSettings(), bridge.listMics()])
      .then(([s, devices]) => {
        if (!alive) return;
        setSettings(s);
        setMics(devices);
        setMicId(s.micId || (devices.find((d) => d.isDefault) ?? devices[0])?.id || "");
        setThemeChoice(
          s.theme === "ink" ? "dark" : s.theme === "paper" ? "light" : "system"
        );
      })
      .catch(() => {
        if (alive) toast("Aethr couldn't load these settings.", "info");
      });
    return () => {
      alive = false;
    };
  }, [toast]);

  // The topbar theme toggle saves settings too; keep this pane's selector in
  // step with whatever was just persisted.
  React.useEffect(() => {
    if (!bridge.isTauri) return;
    let alive = true;
    let off: (() => void) | undefined;
    void import("@tauri-apps/api/event")
      .then(({ listen }) =>
        listen("aethr://settings-changed", () => {
          bridge
            .getSettings()
            .then((s) => {
              if (!alive) return;
              setThemeChoice(
                s.theme === "ink"
                  ? "dark"
                  : s.theme === "paper"
                    ? "light"
                    : "system"
              );
            })
            .catch(() => {});
        })
      )
      .then((unlisten) => {
        if (alive) off = unlisten;
        else unlisten();
      })
      .catch(() => {});
    return () => {
      alive = false;
      off?.();
    };
  }, []);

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
    const next: Settings["theme"] =
      choice === "dark" ? "ink" : choice === "light" ? "paper" : "system";
    update({ theme: next });
    void bridge.setTheme(next);
  };

  // Live meter while a test is running; the backend emits ~16 levels a second.
  React.useEffect(() => {
    let alive = true;
    let off: (() => void) | undefined;
    bridge
      .onMicLevel((level) => {
        if (alive) setMicLevel(level);
      })
      .then((unlisten) => {
        if (alive) off = unlisten;
        else unlisten();
      })
      .catch(() => {});
    return () => {
      alive = false;
      off?.();
    };
  }, []);

  if (!settings) return <Loading />;

  return (
    <>
      <h1 className="h1">How Aethr listens</h1>
      <p style={LEAD}>
        One key starts it, and the words appear where your cursor is.
      </p>

      {/* ---------------- Speaking ---------------- */}
      <section style={SECTION} data-find="speaking">
        <h2 style={SECTION_TITLE}>Speaking</h2>

        <SettingRow
          title="Caps Lock"
          desc="The trigger is fixed to Caps Lock — never a key you type with."
        >
          <span
            style={{
              fontSize: 15,
              lineHeight: 1.5,
              color: "var(--text-secondary)",
              textAlign: "right",
              maxWidth: 320,
            }}
          >
            Hold to talk and release to finish. Double-tap for hands-free, then
            tap once to stop.
          </span>
        </SettingRow>
      </section>

      {/* ---------------- Behaviour ---------------- */}
      <section style={SECTION} data-find="behaviour">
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
          title="Play a sound when Aethr starts and stops"
          desc="A soft cue so you know when it is listening and when the text lands."
        >
          <Switch
            on={settings.sound}
            label="Play a sound when Aethr starts and stops"
            onChange={(sound) => update({ sound })}
          />
        </SettingRow>

        <SettingRow
          title="Paste last dictation"
          desc="Inserts your newest dictation again at the cursor, without recording a new one. Also in the tray menu."
        >
          <span className="row" style={{ gap: 4 }}>
            <Kbd>Ctrl</Kbd>
            <Kbd>Alt</Kbd>
            <Kbd>V</Kbd>
          </span>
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
      <section style={SECTION} data-find="microphone">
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
                <LevelMeter level={micLevel} active={testing} />
              </div>
              <Button
                type="button"
                variant="ghost"
                size="sm"
                disabled={testing}
                onClick={async () => {
                  setTesting(true);
                  setMicLevel(0);
                  setMicReport(null);
                  try {
                    const result = await bridge.testMic(micId ?? "");
                    setMicReport(
                      result.silent
                        ? "Silent — check Windows microphone privacy, or pick another device. Open Settings > Privacy > Microphone and make sure Aethr is allowed."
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
                    setMicLevel(0);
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
      <section style={SECTION} data-find="appearance">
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

      {/* ---------------- Privacy ---------------- */}
      <section style={SECTION} data-find="privacy">
        <h2 style={SECTION_TITLE}>Privacy</h2>

        <SettingRow
          title="Keep history for"
          desc="Older dictations are deleted automatically."
        >
          <RetentionSelect
            value={settings.retentionDays}
            onChange={(retentionDays) => update({ retentionDays })}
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
