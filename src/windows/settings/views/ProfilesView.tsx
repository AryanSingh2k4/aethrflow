import * as React from "react";
import { Layers } from "lucide-react";

import { Segmented, Switch } from "@/components/ui";
import { useToast } from "@/components/ui/Toast";
import { bridge } from "@/lib/api";
import type { Profile, ProfileId, Tone } from "@/lib/types";

const LEAD: React.CSSProperties = {
  marginTop: 10,
  fontSize: 16,
  lineHeight: 1.6,
  color: "var(--text-secondary)",
  maxWidth: 560,
};

type BooleanKey =
  | "autoCaps"
  | "autoPunctuation"
  | "numberConversion"
  | "structuralCommands"
  | "codeConventions"
  | "fillers";

const MICRO: { key: BooleanKey; label: string }[] = [
  { key: "autoCaps", label: "Auto capitals" },
  { key: "autoPunctuation", label: "Sentence punctuation" },
  { key: "numberConversion", label: "Numbers" },
  { key: "structuralCommands", label: "Spoken commands" },
  { key: "codeConventions", label: "Code symbols" },
  { key: "fillers", label: "Strip fillers" },
];

const TONE_OPTIONS: { value: Tone; label: string }[] = [
  { value: "formal", label: "Formal" },
  { value: "casual", label: "Casual" },
  { value: "very-casual", label: "Very casual" },
  { value: "literal", label: "Literal" },
];

const TONE_HINT: Record<Tone, string> = {
  formal: "Full sentences, no contractions.",
  casual: "Contractions, light punctuation.",
  "very-casual": "Lowercase, almost no punctuation.",
  literal: "Exactly as spoken, casing preserved.",
};

function MicroToggle({
  label,
  on,
  onChange,
}: {
  label: string;
  on: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <div className="row between" style={{ gap: 8, minWidth: 0 }}>
      <span
        style={{
          fontSize: 14,
          color: on ? "var(--text-primary)" : "var(--text-secondary)",
          overflow: "hidden",
          textOverflow: "ellipsis",
          whiteSpace: "nowrap",
        }}
      >
        {label}
      </span>
      <span
        style={{
          display: "inline-flex",
          flexShrink: 0,
          transform: "scale(0.82)",
          transformOrigin: "right center",
        }}
      >
        <Switch on={on} onChange={onChange} label={label} />
      </span>
    </div>
  );
}

function Loading() {
  return (
    <>
      <h1 className="h1">Profiles</h1>
      <p style={LEAD}>
        Aethr adapts formatting to the app you&rsquo;re in. Only capitals,
        punctuation and structure change — the meaning stays yours.
      </p>
      <div className="col" aria-hidden style={{ marginTop: 32, gap: 26 }}>
        {[0, 1, 2].map((i) => (
          <div
            key={i}
            className="col"
            style={{
              gap: 10,
              paddingTop: i === 0 ? 0 : 26,
              borderTop: i === 0 ? "none" : "1px solid var(--line)",
            }}
          >
            <span
              style={{
                height: 14,
                width: 120,
                borderRadius: 6,
                background: "var(--ink-750)",
              }}
            />
            <span
              style={{
                height: 10,
                width: "42%",
                borderRadius: 5,
                background: "var(--ink-750)",
                opacity: 0.7,
              }}
            />
          </div>
        ))}
      </div>
    </>
  );
}

export function ProfilesView() {
  const toast = useToast();
  const [profiles, setProfiles] = React.useState<Profile[] | null>(null);

  React.useEffect(() => {
    let alive = true;
    bridge
      .getProfiles()
      .then((next) => {
        if (alive) setProfiles(next);
      })
      .catch(() => {
        if (!alive) return;
        setProfiles([]);
        toast("Aethr couldn't load profiles.", "info");
      });
    return () => {
      alive = false;
    };
  }, [toast]);

  const apply = (id: ProfileId, patch: Partial<Profile>) => {
    setProfiles((prev) =>
      prev ? prev.map((p) => (p.id === id ? { ...p, ...patch } : p)) : prev
    );
    void bridge.updateProfile(id, patch).catch(() => {
      toast("Couldn't save that profile.", "info");
      void bridge
        .getProfiles()
        .then(setProfiles)
        .catch(() => {});
    });
  };

  if (!profiles) return <Loading />;

  return (
    <>
      <h1 className="h1">Profiles</h1>
      <p style={LEAD}>
        Aethr adapts formatting to the app you&rsquo;re in. Only capitals,
        punctuation and structure change — the meaning stays yours.
      </p>

      {profiles.length === 0 ? (
        <div className="hint-bar" style={{ marginTop: 40 }}>
          <Layers />
          <span>
            Profiles couldn&rsquo;t be loaded. Reopen settings to try again.
          </span>
        </div>
      ) : (
        <>
          {profiles.map((profile) => (
            <section
              key={profile.id}
              style={{
                marginTop: 28,
                paddingTop: 26,
                paddingBottom: 8,
                borderTop: "1px solid var(--line)",
              }}
            >
              {/* ---- identity ---- */}
              <div className="row between" style={{ gap: 16 }}>
                <div className="col" style={{ gap: 4, minWidth: 0 }}>
                  <div
                    className="row"
                    style={{ gap: 10, minWidth: 0, alignItems: "baseline" }}
                  >
                    <span
                      style={{
                        fontFamily: "var(--font-display)",
                        fontSize: 22,
                        lineHeight: 1.2,
                        letterSpacing: "-0.01em",
                        color: "var(--text-strong)",
                      }}
                    >
                      {profile.label}
                    </span>
                    {profile.id === "generic" && (
                      <span
                        style={{
                          fontSize: 14,
                          color: "var(--text-secondary)",
                        }}
                      >
                        Fallback
                      </span>
                    )}
                  </div>

                  <span
                    style={{
                      fontSize: 14,
                      color: "var(--text-secondary)",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {profile.apps.length > 0
                      ? profile.apps.join(" · ")
                      : "Everything else"}
                  </span>
                </div>

                <Switch
                  on={profile.enabled}
                  label={`Enable ${profile.label}`}
                  onChange={(enabled) => apply(profile.id, { enabled })}
                />
              </div>

              {profile.id === "generic" && (
                <p
                  style={{
                    marginTop: 8,
                    fontSize: 14,
                    color: "var(--text-secondary)",
                  }}
                >
                  Unknown apps never map to Code.
                </p>
              )}

              {/* ---- micro toggles ---- */}
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: "repeat(3, minmax(0, 1fr))",
                  gap: "14px 28px",
                  marginTop: 18,
                }}
              >
                {MICRO.map((toggle) => (
                  <MicroToggle
                    key={toggle.key}
                    label={toggle.label}
                    on={profile[toggle.key]}
                    onChange={(next) =>
                      apply(profile.id, {
                        [toggle.key]: next,
                      } as Partial<Profile>)
                    }
                  />
                ))}
              </div>

              {/* ---- tone ---- */}
              <div
                className="row between wrap"
                style={{
                  gap: 12,
                  marginTop: 20,
                  paddingTop: 18,
                  borderTop: "1px solid var(--line)",
                }}
              >
                <div className="col" style={{ gap: 2 }}>
                  <span
                    style={{
                      fontSize: 15,
                      fontWeight: 600,
                      color: "var(--text-strong)",
                    }}
                  >
                    Tone
                  </span>
                  <span
                    style={{
                      fontSize: 14,
                      color: "var(--text-secondary)",
                    }}
                  >
                    {TONE_HINT[profile.tone]}
                  </span>
                </div>

                <Segmented
                  value={profile.tone}
                  ariaLabel={`Tone for ${profile.label}`}
                  options={TONE_OPTIONS}
                  onChange={(tone) => apply(profile.id, { tone })}
                />
              </div>
            </section>
          ))}

          <div className="hint-bar" style={{ marginTop: 36 }}>
            <Layers />
            <span>
              The overlay shows the active profile in its mode chip, so you always
              know what Aethr will do before you speak.
            </span>
          </div>
        </>
      )}
    </>
  );
}
