import * as React from "react";
import { ChevronDown, Layers, ShieldCheck } from "lucide-react";

import { Button, EmptyState } from "@/components/ui";
import { useToast } from "@/components/ui/Toast";
import { bridge } from "@/lib/api";
import { relTime } from "@/lib/format";
import type { ProfileId } from "@/lib/types";

const LEAD: React.CSSProperties = {
  marginTop: 8,
  fontSize: 16,
  lineHeight: 1.6,
  color: "var(--text-secondary)",
};

/* ------------------------------------------------------------------ */
/* App-override surface                                                */
/* ------------------------------------------------------------------ */

interface KnownApp {
  exe: string;
  profile: ProfileId;
  lastSeen: number;
  overridden: boolean;
}

interface AppsBridge {
  knownApps(): Promise<KnownApp[]>;
  setAppOverride(exe: string, profile: ProfileId | null): Promise<void>;
  clearAppOverrides(): Promise<void>;
}

const api = bridge as unknown as typeof bridge & AppsBridge;

const PROFILES: { id: ProfileId; label: string }[] = [
  { id: "chat", label: "Chat" },
  { id: "email", label: "Email" },
  { id: "prose", label: "Prose" },
  { id: "code", label: "Code" },
  { id: "terminal", label: "Terminal" },
  { id: "search", label: "Search" },
  { id: "generic", label: "Generic" },
];

const PROFILE_LABEL: Record<ProfileId, string> = {
  chat: "Chat",
  email: "Email",
  prose: "Prose",
  code: "Code",
  terminal: "Terminal",
  search: "Search",
  generic: "Generic",
};

const OPTION_STYLE: React.CSSProperties = {
  background: "var(--linen)",
  color: "var(--ink)",
};

const HOUR = 3_600_000;
const DAY = 24 * HOUR;
const WEEK = 7 * DAY;

type BucketKey = "today" | "week" | "earlier";

const BUCKET_LABEL: Record<BucketKey, string> = {
  today: "Seen today",
  week: "Seen this week",
  earlier: "Earlier",
};

const BUCKET_ORDER: BucketKey[] = ["today", "week", "earlier"];

function executableName(exe: string): string {
  const base = exe.split(/[\\/]/).pop() ?? exe;
  return base.replace(/\.exe$/i, "");
}

/** Executables whose shipped name is not what anyone calls them. */
const PRETTY_NAMES: Record<string, string> = {
  code: "VS Code",
  code_insiders: "VS Code Insiders",
  windowsterminal: "Windows Terminal",
  wt: "Windows Terminal",
  powershell: "PowerShell",
  pwsh: "PowerShell 7",
  cmd: "Command Prompt",
  msedge: "Edge",
  chrome: "Chrome",
  idea64: "IntelliJ IDEA",
  notion: "Notion",
  winword: "Word",
  excel: "Excel",
  outlook: "Outlook",
  teams: "Teams",
  ms_teams: "Teams",
};

function appLabel(exe: string): string {
  const base = executableName(exe).toLowerCase();
  if (PRETTY_NAMES[base]) return PRETTY_NAMES[base];
  const words = executableName(exe)
    .replace(/[-_]+/g, " ")
    .split(/\s+/)
    .filter(Boolean)
    .map((w) => w.charAt(0).toUpperCase() + w.slice(1));
  return words.join(" ") || exe;
}

function appInitial(exe: string): string {
  return executableName(exe).charAt(0).toUpperCase() || "?";
}

function bucketOf(lastSeen: number): BucketKey {
  const age = Math.max(0, Date.now() - lastSeen);
  if (age < DAY) return "today";
  if (age < WEEK) return "week";
  return "earlier";
}

/* ------------------------------------------------------------------ */
/* Native select, dressed as a quiet bordered control                  */
/* ------------------------------------------------------------------ */

function ProfileSelect({
  name,
  value,
  onChange,
}: {
  name: string;
  value: ProfileId | "";
  onChange: (next: ProfileId | "") => void;
}) {
  const [focused, setFocused] = React.useState(false);

  return (
    <span style={{ position: "relative", flexShrink: 0 }}>
      <select
        aria-label={`Profile for ${name}`}
        value={value}
        onChange={(e) => onChange(e.target.value as ProfileId | "")}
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
          color: value ? "var(--text-primary)" : "var(--text-tertiary)",
          fontSize: 14,
          fontWeight: 500,
          lineHeight: 1,
          cursor: "pointer",
          outline: "none",
          maxWidth: 168,
          transition: "border-color 220ms var(--ease-out)",
        }}
      >
        <option value="" style={OPTION_STYLE}>
          Use detected
        </option>
        {PROFILES.map((profile) => (
          <option key={profile.id} value={profile.id} style={OPTION_STYLE}>
            {profile.label}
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

function AppRow({
  app,
  value,
  onChange,
}: {
  app: KnownApp;
  value: ProfileId | "";
  onChange: (next: ProfileId | "") => void;
}) {
  const name = appLabel(app.exe);

  return (
    <div className="list-row">
      <div className="app-dot" aria-hidden>
        {appInitial(app.exe)}
      </div>

      <div className="col grow" style={{ gap: 3, minWidth: 0 }}>
        <span
          style={{
            fontSize: 15,
            fontWeight: 600,
            color: "var(--text-strong)",
          }}
        >
          {name}
        </span>
        <div className="row" style={{ gap: 8, minWidth: 0 }}>
          <span
            className="mono"
            title={app.exe}
            style={{
              minWidth: 0,
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
              color: "var(--text-secondary)",
            }}
          >
            {app.exe}
          </span>
          <span
            style={{
              fontSize: 13,
              color: "var(--text-tertiary)",
              flexShrink: 0,
              whiteSpace: "nowrap",
            }}
          >
            {relTime(app.lastSeen)}
          </span>
        </div>
      </div>

      <ProfileSelect name={name} value={value} onChange={onChange} />
    </div>
  );
}

function Loading() {
  return (
    <>
      <h1 className="h1">Apps</h1>
      <p style={LEAD}>Detection is a guess. You&rsquo;re the truth.</p>
      <div className="col" aria-hidden style={{ marginTop: 32, gap: 26 }}>
        {[0, 1, 2, 3].map((i) => (
          <div key={i} className="row" style={{ gap: 14 }}>
            <span
              style={{
                width: 34,
                height: 34,
                borderRadius: 12,
                background: "var(--ink-750)",
                flexShrink: 0,
              }}
            />
            <div className="col grow" style={{ gap: 8 }}>
              <span
                style={{
                  height: 12,
                  width: 76 + i * 9,
                  borderRadius: 5,
                  background: "var(--ink-750)",
                }}
              />
              <span
                style={{
                  height: 10,
                  width: `${44 - i * 5}%`,
                  borderRadius: 5,
                  background: "var(--ink-750)",
                  opacity: 0.7,
                }}
              />
            </div>
            <span
              style={{
                width: 96,
                height: 34,
                borderRadius: 12,
                background: "var(--ink-750)",
                flexShrink: 0,
              }}
            />
          </div>
        ))}
      </div>
    </>
  );
}

export function AppsView() {
  const toast = useToast();
  const [apps, setApps] = React.useState<KnownApp[] | null>(null);
  const [failed, setFailed] = React.useState(false);
  const [overrides, setOverrides] = React.useState<
    Record<string, ProfileId | null>
  >({});
  const [resetting, setResetting] = React.useState(false);

  React.useEffect(() => {
    let alive = true;

    api
      .knownApps()
      .then((next) => {
        if (alive) setApps(next);
      })
      .catch(() => {
        if (!alive) return;
        setApps([]);
        setFailed(true);
        toast("Aethr couldn't read your known apps.", "info");
      });

    return () => {
      alive = false;
    };
  }, [toast]);

  const setOverride = async (app: KnownApp, next: ProfileId | "") => {
    const exe = app.exe;
    const previous = overrides[exe];
    const name = appLabel(exe);

    setOverrides((prev) => ({ ...prev, [exe]: next === "" ? null : next }));

    try {
      await api.setAppOverride(exe, next === "" ? null : next);
      toast(
        next === ""
          ? `${name} follows detection again`
          : `${name} will use ${PROFILE_LABEL[next]}`
      );
    } catch {
      setOverrides((prev) => {
        const copy = { ...prev };
        if (previous === undefined) delete copy[exe];
        else copy[exe] = previous;
        return copy;
      });
      toast("Couldn't save that override.", "info");
    }
  };

  const overriddenExes = Object.keys(overrides).filter(
    (exe) => overrides[exe] !== null && overrides[exe] !== undefined
  );

  const anyOverridden =
    (apps?.some((app) => app.overridden) ?? false) || overriddenExes.length > 0;

  const resetAll = async () => {
    if (resetting || !anyOverridden) return;
    setResetting(true);

    try {
      await api.clearAppOverrides();
      const next = await api.knownApps();
      setApps(next);
      setOverrides({});
      toast("Every app follows detection again");
    } catch {
      toast("Couldn't reset every override.", "info");
    } finally {
      setResetting(false);
    }
  };

  const groups = React.useMemo(() => {
    if (!apps) return [];
    const buckets: Record<BucketKey, KnownApp[]> = {
      today: [],
      week: [],
      earlier: [],
    };

    for (const app of apps) buckets[bucketOf(app.lastSeen)].push(app);
    for (const key of BUCKET_ORDER) {
      buckets[key].sort((a, b) => b.lastSeen - a.lastSeen);
    }

    return BUCKET_ORDER.filter((key) => buckets[key].length > 0).map((key) => ({
      key,
      label: BUCKET_LABEL[key],
      rows: buckets[key].map((app) => ({ app })),
    }));
  }, [apps]);

  if (!apps) return <Loading />;

  return (
    <>
      <div
        className="row between"
        style={{ gap: 16, alignItems: "flex-end" }}
      >
        <div className="col" style={{ minWidth: 0 }}>
          <h1 className="h1">Apps</h1>
          <p style={LEAD}>Detection is a guess. You&rsquo;re the truth.</p>
        </div>

        {apps.length > 0 && (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            disabled={!anyOverridden || resetting}
            onClick={() => void resetAll()}
            style={{ flexShrink: 0 }}
          >
            Reset all overrides
          </Button>
        )}
      </div>

      {failed && (
        <div className="hint-bar" style={{ marginTop: 28 }}>
          <Layers />
          <span>
            Aethr couldn&rsquo;t read the app list. Reopen settings to try
            again.
          </span>
        </div>
      )}

      {apps.length === 0 ? (
        <div className="col" style={{ gap: 16, marginTop: 24 }}>
          <EmptyState
            icon={<Layers />}
            title="No apps seen yet"
            body="Dictate somewhere once and it will show up here."
          />

          <div className="hint-bar">
            <ShieldCheck />
            <span>Unknown apps fall back to Generic, never to Code.</span>
          </div>
        </div>
      ) : (
        <div className="col" style={{ gap: 36, marginTop: 32 }}>
          {groups.map((group) => (
            <div key={group.key}>
              <h3
                style={{
                  fontSize: 13,
                  fontWeight: 600,
                  color: "var(--text-secondary)",
                  marginBottom: 2,
                }}
              >
                {group.label}
              </h3>

              {group.rows.map(({ app }) => {
                const override = overrides[app.exe];
                const value: ProfileId | "" =
                  override === undefined ? app.profile : override ?? "";

                return (
                  <AppRow
                    key={app.exe}
                    app={app}
                    value={value}
                    onChange={(next) => void setOverride(app, next)}
                  />
                );
              })}
            </div>
          ))}

          <div className="hint-bar">
            <ShieldCheck />
            <span>Unknown apps fall back to Generic, never to Code.</span>
          </div>
        </div>
      )}
    </>
  );
}
