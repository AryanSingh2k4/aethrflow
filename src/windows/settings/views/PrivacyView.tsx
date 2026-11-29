import * as React from "react";
import { Cpu, Download, Folder, Mic, MousePointer2 } from "lucide-react";

import { Button, SettingRow, Switch } from "@/components/ui";
import { useToast } from "@/components/ui/Toast";
import { bridge } from "@/lib/api";

const UPDATE_KEY = "aethr.updateCheck";

const DATA_PATH = "%APPDATA%\\Aethr Flow\\history.json";

const FACTS: { title: string; body: string }[] = [
  {
    title: "Works offline",
    body: "After setup, Aethr needs no connection. The one-time model download is the only time it reaches out.",
  },
  {
    title: "No telemetry, ever",
    body: "No analytics, no crash pings, no account. If you ever send a diagnostic, you press the button yourself.",
  },
  {
    title: "Yours to delete",
    body: "History lives in a single file on this PC. Export it or wipe it, and it’s gone.",
  },
];

function readUpdateCheck(): boolean {
  try {
    return window.localStorage.getItem(UPDATE_KEY) !== "off";
  } catch {
    return true;
  }
}

/** A 1 px ink arrow. No fill, no glow — just a line with a point. */
function FlowArrow() {
  return (
    <span
      aria-hidden
      style={{
        position: "relative",
        flex: "0 1 56px",
        minWidth: 18,
        height: 1,
        background: "var(--text-tertiary)",
      }}
    >
      <span
        style={{
          position: "absolute",
          right: 0,
          top: -2.5,
          width: 5,
          height: 5,
          borderTop: "1px solid var(--text-tertiary)",
          borderRight: "1px solid var(--text-tertiary)",
          transform: "rotate(45deg)",
        }}
      />
    </span>
  );
}

function FlowLabel({ icon, children }: { icon: React.ReactNode; children: React.ReactNode }) {
  return (
    <span
      className="row"
      style={{
        alignItems: "center",
        gap: 7,
        flexShrink: 0,
        fontSize: 15,
        fontWeight: 600,
        color: "var(--ink)",
        whiteSpace: "nowrap",
      }}
    >
      <span style={{ display: "inline-flex", color: "var(--text-secondary)" }}>{icon}</span>
      {children}
    </span>
  );
}

export function PrivacyView() {
  const toast = useToast();
  const [updateCheck, setUpdateCheck] = React.useState(readUpdateCheck);
  const [confirmDelete, setConfirmDelete] = React.useState(false);
  const [busy, setBusy] = React.useState(false);

  React.useEffect(() => {
    if (!confirmDelete) return;
    const t = window.setTimeout(() => setConfirmDelete(false), 4200);
    return () => window.clearTimeout(t);
  }, [confirmDelete]);

  const toggleUpdateCheck = (next: boolean) => {
    setUpdateCheck(next);
    try {
      window.localStorage.setItem(UPDATE_KEY, next ? "on" : "off");
    } catch {
      /* preview storage may be unavailable; the switch still reflects the choice */
    }
  };

  const exportHistory = async () => {
    try {
      const json = await bridge.exportHistory();
      await bridge.copy(json);
      toast("History copied");
    } catch {
      toast("Couldn’t export history", "info");
    }
  };

  const deleteEverything = async () => {
    if (!confirmDelete) {
      setConfirmDelete(true);
      return;
    }
    if (busy) return;
    setBusy(true);
    try {
      await bridge.clearHistory();
      setConfirmDelete(false);
      toast("Everything deleted");
    } catch {
      toast("Couldn’t delete history", "info");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={{ paddingTop: 8 }}>
      {/* ---- hero ---- */}
      <div
        className="col"
        style={{
          alignItems: "center",
          textAlign: "center",
          padding: "12px 0 48px",
          gap: 18,
        }}
      >
        <h1
          className="display"
          style={{ fontSize: 56, lineHeight: 1.04, letterSpacing: "-0.02em" }}
        >
          Your voice never
          <br />
          <em>leaves this machine.</em>
        </h1>
        <p
          style={{
            maxWidth: 440,
            fontSize: 17,
            lineHeight: 1.55,
            color: "var(--text-secondary)",
          }}
        >
          There is no server to send audio to — Aethr turns speech into text on
          this PC.
        </p>
      </div>

      {/* ---- data flow, drawn flat ---- */}
      <div className="col" style={{ alignItems: "center" }}>
        <div
          className="row"
          style={{ width: "100%", alignItems: "center", gap: 14, marginBottom: 34 }}
        >
          <span
            aria-hidden
            style={{ flex: 1, borderTop: "1px dashed var(--line-strong)" }}
          />
          <span
            style={{
              fontSize: 13,
              color: "var(--text-tertiary)",
              textDecoration: "line-through",
              textDecorationThickness: "1px",
              whiteSpace: "nowrap",
            }}
          >
            the internet
          </span>
          <span
            aria-hidden
            style={{ flex: 1, borderTop: "1px dashed var(--line-strong)" }}
          />
        </div>

        <div
          className="row"
          style={{
            width: "100%",
            justifyContent: "center",
            alignItems: "center",
            gap: 14,
          }}
        >
          <FlowLabel icon={<Mic size={16} />}>Your mic</FlowLabel>
          <FlowArrow />
          <FlowLabel icon={<Cpu size={16} />}>Aethr, on this PC</FlowLabel>
          <FlowArrow />
          <FlowLabel icon={<MousePointer2 size={16} />}>Your cursor</FlowLabel>
        </div>

        <p
          style={{
            marginTop: 20,
            maxWidth: 420,
            fontSize: 14,
            lineHeight: 1.55,
            color: "var(--text-tertiary)",
            textAlign: "center",
          }}
        >
          Audio and text stay in memory. The only thing that leaves is a
          keystroke.
        </p>
      </div>

      {/* ---- three facts ---- */}
      <div style={{ marginTop: 48 }}>
        {FACTS.map((fact, i) => (
          <div
            key={fact.title}
            style={{
              display: "grid",
              gridTemplateColumns: "180px minmax(0, 1fr)",
              gap: 24,
              padding: "20px 0",
              borderTop: "1px solid var(--line)",
              borderBottom:
                i === FACTS.length - 1 ? "1px solid var(--line)" : undefined,
            }}
          >
            <span style={{ fontSize: 15, fontWeight: 600, color: "var(--ink)" }}>
              {fact.title}
            </span>
            <span
              style={{
                fontSize: 15,
                lineHeight: 1.6,
                color: "var(--text-secondary)",
              }}
            >
              {fact.body}
            </span>
          </div>
        ))}
      </div>

      {/* ---- what can touch the network ---- */}
      <section style={{ marginTop: 56 }}>
        <h2 className="h2">What can touch the network</h2>
        <p
          style={{
            marginTop: 8,
            maxWidth: 520,
            fontSize: 15,
            lineHeight: 1.55,
            color: "var(--text-secondary)",
          }}
        >
          A version check you can turn off, and one download at setup. Nothing
          else.
        </p>

        <div style={{ marginTop: 14 }}>
          <SettingRow
            title="Update check"
            desc={
              <span style={{ fontSize: 15 }}>
                Fetches a version number. No identifiers, no payload.
              </span>
            }
          >
            <Switch
              on={updateCheck}
              onChange={toggleUpdateCheck}
              label="Update check"
            />
          </SettingRow>

          <SettingRow
            title="Model download"
            desc={
              <span style={{ fontSize: 15 }}>
                Once, at setup, from a fixed address.
              </span>
            }
          >
            <span style={{ fontSize: 15, color: "var(--text-secondary)" }}>
              Once
            </span>
          </SettingRow>

          <SettingRow
            title="Everything else"
            desc={
              <span style={{ fontSize: 15 }}>
                Your audio, your text, your dictionary, your history.
              </span>
            }
          >
            <span style={{ fontSize: 15, color: "var(--text-secondary)" }}>
              Never
            </span>
          </SettingRow>
          <div className="hairline" />
        </div>
      </section>

      {/* ---- controls ---- */}
      <div
        className="row wrap"
        style={{ marginTop: 40, gap: 12, alignItems: "center" }}
      >
        <Button variant="ghost" onClick={() => void exportHistory()}>
          <Download />
          Export history
        </Button>
        <Button
          variant="danger"
          onClick={() => void deleteEverything()}
          disabled={busy}
        >
          {confirmDelete ? "Click again to delete everything" : "Delete everything"}
        </Button>
      </div>

      <div
        className="row"
        style={{ marginTop: 14, gap: 8, alignItems: "center" }}
      >
        <Folder
          size={14}
          style={{ color: "var(--text-tertiary)", flexShrink: 0 }}
        />
        <span className="mono" style={{ color: "var(--text-secondary)" }}>
          {DATA_PATH}
        </span>
      </div>

      <p
        style={{
          marginTop: 40,
          paddingTop: 20,
          borderTop: "1px solid var(--line)",
          fontSize: 15,
          lineHeight: 1.6,
          color: "var(--text-secondary)",
        }}
      >
        In beta, everything is free. At 1.0 it becomes a one-time purchase —
        beta users keep 50% for life.
      </p>
    </div>
  );
}
