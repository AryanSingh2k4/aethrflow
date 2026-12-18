import * as React from "react";
import { Layers } from "lucide-react";

import { FixChip, Switch } from "@/components/ui";
import { useToast } from "@/components/ui/Toast";
import { bridge } from "@/lib/api";
import type { OutputPreview, Profile, ProfileId } from "@/lib/types";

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

const STEPS: { title: string; body: string }[] = [
  {
    title: "Snippets",
    body: "Spoken triggers expand to the text you saved.",
  },
  {
    title: "Vocabulary",
    body: "Names on your list replace near-misses and bias the recogniser.",
  },
  {
    title: "Profile rules",
    body: "Capitals, punctuation, numbers, commands and symbols for the active app.",
  },
  {
    title: "Insert",
    body: "Types or pastes into the focused app. Never a password field or admin window.",
  },
];

const SAMPLE = "um so let's ship the the beta on friday";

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

export function ProfilesView() {
  const toast = useToast();
  const [profiles, setProfiles] = React.useState<Profile[] | null>(null);
  const [draft, setDraft] = React.useState(SAMPLE);
  const [previewProfile, setPreviewProfile] = React.useState<ProfileId>("chat");
  const [preview, setPreview] = React.useState<OutputPreview | null>(null);
  const [previewError, setPreviewError] = React.useState<string | null>(null);
  const [previewing, setPreviewing] = React.useState(false);
  const [previewRev, setPreviewRev] = React.useState(0);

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

  // Live preview against the real backend rule engine (browser preview uses a
  // rough client-side stand-in). Debounced so typing stays smooth.
  React.useEffect(() => {
    const text = draft.trim();
    if (!text) {
      setPreview(null);
      setPreviewError(null);
      setPreviewing(false);
      return;
    }
    let alive = true;
    setPreviewing(true);
    const timer = window.setTimeout(() => {
      bridge
        .previewOutput(text, previewProfile)
        .then((result) => {
          if (!alive) return;
          setPreview(result);
          setPreviewError(null);
        })
        .catch((error) => {
          if (!alive) return;
          setPreview(null);
          setPreviewError(
            error instanceof Error ? error.message : String(error ?? "Preview failed.")
          );
        })
        .finally(() => {
          if (alive) setPreviewing(false);
        });
    }, 160);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [draft, previewProfile, previewRev]);

  const apply = (id: ProfileId, patch: Partial<Profile>) => {
    setProfiles((prev) =>
      prev ? prev.map((p) => (p.id === id ? { ...p, ...patch } : p)) : prev
    );
    void bridge
      .updateProfile(id, patch)
      .then(() => setPreviewRev((rev) => rev + 1))
      .catch(() => {
        toast("Couldn't save that profile.", "info");
        void bridge
          .getProfiles()
          .then(setProfiles)
          .catch(() => {});
      });
  };

  const previewLabel =
    profiles?.find((p) => p.id === previewProfile)?.label ?? "Generic";
  const snippetExpanded =
    preview !== null && preview.expanded !== preview.raw && preview.expanded.length > 0;

  return (
    <>
      <h1 className="h1">Profiles</h1>
      <p style={LEAD}>
        Aethr adapts formatting to the app you&rsquo;re in. Only capitals,
        punctuation and structure change — the meaning stays yours.
      </p>

      {/* ---- Output: steps + try it ---- */}
      <section className="output-grid" data-find="try">
        <div className="output-steps">
          <h2 className="h3">What runs on every dictation</h2>
          <ol className="output-steps__list">
            {STEPS.map((step, i) => (
              <li key={step.title}>
                <span className="output-steps__num" aria-hidden>
                  {i + 1}
                </span>
                <div style={{ minWidth: 0 }}>
                  <span className="output-steps__title">{step.title}</span>
                  <p>{step.body}</p>
                </div>
              </li>
            ))}
          </ol>
        </div>

        <div className="output-try">
          <div className="output-try__head">
            <h2 className="h3">Try it</h2>
            <label className="output-select">
              <span className="sr-only">Profile to preview</span>
              <select
                value={previewProfile}
                aria-label="Profile to preview"
                onChange={(e) => setPreviewProfile(e.target.value as ProfileId)}
              >
                {(profiles ?? []).map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.label}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <p className="output-try__hint">
            Type a sentence the way you&rsquo;d say it. Aethr runs the real rules
            for this profile; nothing is recorded.
          </p>
          <textarea
            className="input textarea output-try__input"
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            rows={3}
            spellCheck={false}
            aria-label="Sentence to preview"
            placeholder="Say something…"
          />

          <div className="output-try__result" aria-live="polite">
            {!draft.trim() ? (
              <p className="output-try__placeholder">
                Your preview appears here as you type.
              </p>
            ) : previewError ? (
              <p className="output-try__error">{previewError}</p>
            ) : preview ? (
              <>
                <div className="output-pair">
                  <div>
                    <span className="output-pair__label">You said</span>
                    <p className="output-pair__raw">{preview.raw}</p>
                  </div>
                  <div>
                    <span className="output-pair__label">
                      Aethr writes · {previewLabel}
                    </span>
                    <p className="output-pair__final">{preview.final || "—"}</p>
                  </div>
                </div>
                {snippetExpanded && (
                  <p className="output-try__snippet">
                    Snippets expanded: {preview.expanded}
                  </p>
                )}
                {preview.fixes.length > 0 && (
                  <div className="row wrap" style={{ gap: 6, marginTop: 12 }}>
                    {preview.fixes.map((fix, i) => (
                      <FixChip key={`${fix.kind}-${fix.label}-${i}`} fix={fix} />
                    ))}
                  </div>
                )}
              </>
            ) : (
              <p className="output-try__placeholder">
                {previewing ? "Running the rules…" : "Your preview appears here."}
              </p>
            )}
          </div>
        </div>
      </section>

      {profiles && profiles.length === 0 ? (
        <div className="hint-bar" style={{ marginTop: 40 }}>
          <Layers />
          <span>
            Profiles couldn&rsquo;t be loaded. Reopen settings to try again.
          </span>
        </div>
      ) : profiles ? (
        <div data-find="profiles">
          <div className="output-profiles-head">
            <h2 className="h3">Profiles</h2>
            <span>One per kind of app. All start enabled.</span>
          </div>
          {profiles.map((profile) => (
            <section
              key={profile.id}
              style={{
                marginTop: 20,
                paddingTop: 24,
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
            </section>
          ))}

          <div className="hint-bar" style={{ marginTop: 36 }}>
            <Layers />
            <span>
              The overlay shows the active profile in its mode chip, so you always
              know what Aethr will do before you speak.
            </span>
          </div>
        </div>
      ) : null}
    </>
  );
}
