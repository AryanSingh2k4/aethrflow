import * as React from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { Trash2, Zap } from "lucide-react";

import {
  Button,
  Chip,
  EmptyState,
  IconButton,
  Input,
  Textarea,
} from "@/components/ui";
import { useToast } from "@/components/ui/Toast";
import { bridge } from "@/lib/api";
import type { Snippet } from "@/lib/types";

const EASE: [number, number, number, number] = [0.22, 1, 0.36, 1];

function PaneHeader() {
  return (
    <header style={{ paddingBottom: 30 }}>
      <h1 className="h1">Snippets</h1>
      <p
        className="muted"
        style={{ marginTop: 10, fontSize: 15, lineHeight: 1.55, maxWidth: "48ch" }}
      >
        Say a short phrase. Aethr types the whole thing.
      </p>
    </header>
  );
}

function Loading() {
  return (
    <>
      <PaneHeader />
      <div className="col" style={{ gap: 18 }}>
        {[88, 88, 88].map((width, i) => (
          <span
            key={i}
            style={{
              height: i === 0 ? 120 : 14,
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

export function SnippetsView() {
  const toast = useToast();
  const reduce = useReducedMotion();
  const [snippets, setSnippets] = React.useState<Snippet[]>([]);
  const [loaded, setLoaded] = React.useState(false);
  const [trigger, setTrigger] = React.useState("");
  const [expansion, setExpansion] = React.useState("");
  const [busy, setBusy] = React.useState(false);

  const rowMotion = {
    duration: reduce ? 0.03 : 0.22,
    ease: EASE,
  };

  React.useEffect(() => {
    let alive = true;
    bridge
      .listSnippets()
      .then((next) => {
        if (!alive) return;
        setSnippets(next);
        setLoaded(true);
      })
      .catch(() => {
        if (!alive) return;
        setLoaded(true);
        toast("Aethr couldn't load your snippets.", "info");
      });
    return () => {
      alive = false;
    };
  }, [toast]);

  const canSave =
    trigger.trim().length > 0 && expansion.trim().length > 0 && !busy;

  const save = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!canSave) return;
    setBusy(true);
    try {
      const next = await bridge.addSnippet(trigger.trim(), expansion.trim());
      setSnippets(next);
      setTrigger("");
      setExpansion("");
      toast("Saved — say it in any app.");
    } catch {
      toast("Couldn't save that snippet.", "info");
    } finally {
      setBusy(false);
    }
  };

  const remove = async (id: string) => {
    const previous = snippets;
    setSnippets((prev) => prev.filter((s) => s.id !== id));
    try {
      setSnippets(await bridge.removeSnippet(id));
    } catch {
      setSnippets(previous);
      toast("Couldn't remove that snippet.", "info");
    }
  };

  if (!loaded) return <Loading />;

  return (
    <>
      <PaneHeader />

      {/* ---------------- New snippet ---------------- */}
      <form onSubmit={save} style={{ paddingBottom: 28 }}>
        <div className="col gap-3">
          <label className="field">
            <span className="field__label" style={{ fontSize: 15 }}>
              When I say
            </span>
            <Input
              value={trigger}
              onChange={(e) => setTrigger(e.target.value)}
              placeholder="my address"
              autoComplete="off"
            />
          </label>

          <label className="field">
            <span className="field__label" style={{ fontSize: 15 }}>
              Aethr types
            </span>
            <Textarea
              value={expansion}
              onChange={(e) => setExpansion(e.target.value)}
              placeholder="14 Rosewood Lane, Flat 3, Bristol BS1 4TQ"
              rows={3}
            />
          </label>
        </div>

        <div
          className="row"
          style={{ justifyContent: "flex-end", marginTop: 18 }}
        >
          <Button type="submit" variant="primary" disabled={!canSave}>
            Save snippet
          </Button>
        </div>
      </form>

      {/* ---------------- Saved snippets ---------------- */}
      {snippets.length === 0 ? (
        <EmptyState
          icon={<Zap />}
          title="No snippets yet"
          body="Save an address, a signature, or anything you type often."
        />
      ) : (
        <div className="list">
          <AnimatePresence initial={false}>
            {snippets.map((snippet) => (
              <motion.div
                key={snippet.id}
                className="list-row"
                layout
                initial={false}
                exit={{ opacity: 0, transition: rowMotion }}
                transition={rowMotion}
              >
                <Chip>
                  <span
                    className="mono"
                    style={{
                      fontSize: 12,
                      maxWidth: 150,
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {snippet.trigger}
                  </span>
                </Chip>

                <span
                  aria-hidden
                  style={{
                    flexShrink: 0,
                    fontSize: 15,
                    lineHeight: 1,
                    color: "var(--text-faint)",
                  }}
                >
                  —
                </span>

                <span
                  className="grow"
                  title={snippet.expansion}
                  style={{
                    minWidth: 0,
                    fontFamily: "var(--font-display)",
                    fontSize: 20,
                    lineHeight: 1.3,
                    color: "var(--text-strong)",
                    display: "-webkit-box",
                    WebkitLineClamp: 2,
                    WebkitBoxOrient: "vertical",
                    overflow: "hidden",
                    whiteSpace: "pre-wrap",
                  }}
                >
                  {snippet.expansion}
                </span>

                <span
                  className="muted tnum"
                  style={{
                    fontSize: 14,
                    flexShrink: 0,
                    minWidth: 62,
                    textAlign: "right",
                  }}
                >
                  {snippet.uses > 0 ? `${snippet.uses} uses` : "Unused"}
                </span>

                <IconButton
                  type="button"
                  aria-label={`Remove ${snippet.trigger}`}
                  title="Remove"
                  onClick={() => remove(snippet.id)}
                >
                  <Trash2 />
                </IconButton>
              </motion.div>
            ))}
          </AnimatePresence>
        </div>
      )}

      <div className="hint-bar" style={{ marginTop: 26, fontSize: 15 }}>
        <Zap />
        <span>
          Try it: say “insert my address” and Aethr types the whole line.
        </span>
      </div>
    </>
  );
}
