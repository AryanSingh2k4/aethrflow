import * as React from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { Sparkles, SpellCheck, Trash2 } from "lucide-react";

import {
  Button,
  EmptyState,
  IconButton,
  Input,
  SettingRow,
  Sticker,
  Switch,
} from "@/components/ui";
import { useToast } from "@/components/ui/Toast";
import { bridge } from "@/lib/api";
import type { Term } from "@/lib/types";

const EASE: [number, number, number, number] = [0.22, 1, 0.36, 1];

function PaneHeader() {
  return (
    <header style={{ paddingBottom: 30 }}>
      <h1 className="h1">Vocabulary</h1>
      <p
        className="muted"
        style={{ marginTop: 10, fontSize: 15, lineHeight: 1.55, maxWidth: "48ch" }}
      >
        The names and jargon Aethr should never get wrong.
      </p>
    </header>
  );
}

function Loading() {
  return (
    <>
      <PaneHeader />
      <div className="col" style={{ gap: 18 }}>
        {[92, 92, 92].map((width, i) => (
          <span
            key={i}
            style={{
              height: i === 0 ? 64 : 14,
              width: i === 0 ? "100%" : `${width - i * 8}%`,
              borderRadius: i === 0 ? 10 : 7,
              background: "var(--ink-700)",
              opacity: i === 0 ? 0.7 : 0.55,
            }}
          />
        ))}
      </div>
    </>
  );
}

export function VocabularyView() {
  const toast = useToast();
  const reduce = useReducedMotion();
  const [terms, setTerms] = React.useState<Term[]>([]);
  const [loaded, setLoaded] = React.useState(false);
  const [autoDictionary, setAutoDictionary] = React.useState(true);
  const [term, setTerm] = React.useState("");
  const [sounds, setSounds] = React.useState("");
  const [busy, setBusy] = React.useState(false);

  const rowMotion = {
    duration: reduce ? 0.03 : 0.22,
    ease: EASE,
  };

  React.useEffect(() => {
    let alive = true;
    Promise.all([bridge.listTerms(), bridge.getSettings()])
      .then(([words, settings]) => {
        if (!alive) return;
        setTerms(words);
        setAutoDictionary(settings.autoDictionary);
        setLoaded(true);
      })
      .catch(() => {
        if (!alive) return;
        setLoaded(true);
        toast("Aethr couldn't load your vocabulary.", "info");
      });
    return () => {
      alive = false;
    };
  }, [toast]);

  const canAdd = term.trim().length > 0 && !busy;

  const addTerm = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!canAdd) return;
    setBusy(true);
    try {
      const soundsLike = Array.from(
        new Set(
          sounds
            .split(",")
            .map((s) => s.trim())
            .filter(Boolean)
        )
      );
      const next = await bridge.addTerm(term.trim(), soundsLike);
      setTerms(next);
      setTerm("");
      setSounds("");
      toast("Added — Aethr will listen for it.");
    } catch {
      toast("Couldn't add that word.", "info");
    } finally {
      setBusy(false);
    }
  };

  const removeTerm = async (id: string) => {
    const previous = terms;
    setTerms((prev) => prev.filter((t) => t.id !== id));
    try {
      setTerms(await bridge.removeTerm(id));
    } catch {
      setTerms(previous);
      toast("Couldn't remove that word.", "info");
    }
  };

  const toggleLearn = (next: boolean) => {
    setAutoDictionary(next);
    void bridge.saveSettings({ autoDictionary: next }).catch(() => {
      setAutoDictionary(!next);
      toast("Couldn't save that change.", "info");
    });
  };

  if (!loaded) return <Loading />;

  return (
    <>
      <PaneHeader />

      {/* ---------------- Add a word ---------------- */}
      <form onSubmit={addTerm} style={{ paddingBottom: 28 }}>
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "minmax(0, 1fr) minmax(0, 1.3fr)",
            gap: 18,
          }}
        >
          <label className="field">
            <span className="field__label" style={{ fontSize: 15 }}>
              Word
            </span>
            <Input
              value={term}
              onChange={(e) => setTerm(e.target.value)}
              placeholder="Kubernetes"
              spellCheck={false}
              autoComplete="off"
            />
          </label>

          <label className="field">
            <span className="field__label" style={{ fontSize: 15 }}>
              Sounds like
            </span>
            <Input
              value={sounds}
              onChange={(e) => setSounds(e.target.value)}
              placeholder="kuberneties, kube internets"
              spellCheck={false}
              autoComplete="off"
            />
          </label>
        </div>

        <div
          className="row"
          style={{ justifyContent: "flex-end", marginTop: 18 }}
        >
          <Button type="submit" variant="primary" disabled={!canAdd}>
            Add word
          </Button>
        </div>
      </form>

      {/* ---------------- Words ---------------- */}
      {terms.length === 0 ? (
        <EmptyState
          icon={<SpellCheck />}
          title="No words yet"
          body="Add a name once and Aethr will spell it right every time."
        />
      ) : (
        <div className="list">
          <AnimatePresence initial={false}>
            {terms.map((entry) => (
              <motion.div
                key={entry.id}
                className="list-row"
                layout
                initial={false}
                exit={{ opacity: 0, transition: rowMotion }}
                transition={rowMotion}
              >
                <div
                  className="col grow"
                  style={{ gap: 5, minWidth: 0 }}
                >
                  <div className="row gap-2 wrap" style={{ minWidth: 0 }}>
                    <span
                      style={{
                        fontSize: 15,
                        fontWeight: 600,
                        color: "var(--text-strong)",
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {entry.term}
                    </span>
                    {entry.learned && (
                      <Sticker tone="neutral" tilt="right">
                        Learned
                      </Sticker>
                    )}
                  </div>

                  {entry.soundsLike.length > 0 && (
                    <span
                      className="mono"
                      style={{
                        color: "var(--text-secondary)",
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {entry.soundsLike.join(", ")}
                    </span>
                  )}
                </div>

                <span
                  className="muted tnum"
                  style={{
                    fontSize: 14,
                    flexShrink: 0,
                    minWidth: 62,
                    textAlign: "right",
                  }}
                >
                  {entry.uses > 0 ? `${entry.uses} uses` : "Unused"}
                </span>

                <IconButton
                  type="button"
                  aria-label={`Remove ${entry.term}`}
                  title="Remove"
                  onClick={() => removeTerm(entry.id)}
                >
                  <Trash2 />
                </IconButton>
              </motion.div>
            ))}
          </AnimatePresence>
        </div>
      )}

      {/* ---------------- Learning ---------------- */}
      <div style={{ marginTop: 30 }}>
        <SettingRow
          title="Learn from my corrections"
          desc="When you fix a word mid-sentence, Aethr adds it here."
        >
          <Switch
            on={autoDictionary}
            label="Learn from my corrections"
            onChange={toggleLearn}
          />
        </SettingRow>
      </div>

      <div className="hint-bar" style={{ marginTop: 26, fontSize: 15 }}>
        <Sparkles />
        <span>
          Names are matched by sound, so a near miss still lands on the right
          spelling.
        </span>
      </div>
    </>
  );
}
