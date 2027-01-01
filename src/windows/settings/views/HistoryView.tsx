import * as React from "react";
import {
  ClipboardPaste,
  Clock3,
  Copy,
  Pin,
  PinOff,
  Search,
  Trash2,
} from "lucide-react";

import {
  Button,
  EmptyState,
  FixChip,
  IconButton,
  Input,
} from "@/components/ui";
import { useToast } from "@/components/ui/Toast";
import { bridge } from "@/lib/api";
import { relTime } from "@/lib/format";
import type { Dictation, Profile, ProfileId, Settings } from "@/lib/types";

function appInitial(app: string): string {
  return app.trim().charAt(0).toUpperCase() || "A";
}

function engineLabel(engine?: string): string {
  if (!engine) return "Not recorded";
  const e = engine.toLowerCase();
  if (e.includes("whisper") || e === "main") return "Whisper";
  if (e.includes("powershell") || e.includes("sapi") || e.includes("windows")) {
    return "Windows Speech";
  }
  if (e === "mock") return "Mock";
  return engine;
}

function fullDate(at: number): string {
  return new Date(at).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

function FilterChip({
  active,
  onClick,
  children,
}: {
  active: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      className="chip history-chip"
      onClick={onClick}
      aria-pressed={active}
      data-active={active}
    >
      {children}
    </button>
  );
}

function goToRetention() {
  window.location.hash = "#/general";
  window.setTimeout(() => {
    const el = document.querySelector('[data-find="privacy"]');
    if (!el) return;
    el.scrollIntoView({ behavior: "smooth", block: "start" });
    el.classList.add("find-flash");
    window.setTimeout(() => el.classList.remove("find-flash"), 1400);
  }, 120);
}

export function HistoryView() {
  const toast = useToast();
  const [items, setItems] = React.useState<Dictation[]>([]);
  const [loaded, setLoaded] = React.useState(false);
  const [profiles, setProfiles] = React.useState<Profile[]>([]);
  const [settings, setSettings] = React.useState<Settings | null>(null);
  const [query, setQuery] = React.useState("");
  const [filter, setFilter] = React.useState<ProfileId | "all">("all");
  const [selectedId, setSelectedId] = React.useState<string | null>(null);
  const [confirmClear, setConfirmClear] = React.useState(false);
  const [confirmDeleteId, setConfirmDeleteId] = React.useState<string | null>(
    null
  );
  const [busy, setBusy] = React.useState(false);
  const [pendingRow, setPendingRow] = React.useState<string | null>(null);

  const searchRef = React.useRef<HTMLInputElement | null>(null);
  const detailRef = React.useRef<HTMLDivElement | null>(null);

  React.useEffect(() => {
    let alive = true;
    Promise.all([
      bridge.listDictations(),
      bridge.getProfiles(),
      bridge.getSettings(),
    ])
      .then(([ds, ps, s]) => {
        if (!alive) return;
        const sorted = [...ds].sort((a, b) => b.at - a.at);
        setItems(sorted);
        setProfiles(ps);
        setSettings(s);
        setSelectedId((current) => current ?? sorted[0]?.id ?? null);
      })
      .catch(() => { if (alive) toast("Couldn’t load history", "info"); })
      .finally(() => {
        if (alive) setLoaded(true);
      });
    return () => {
      alive = false;
    };
  }, [toast]);

  React.useEffect(() => {
    if (!bridge.isTauri) return;
    let alive = true;
    let unsubscribe: (() => void) | undefined;
    const refresh = () => {
      void bridge.listDictations().then((rows) => {
        if (alive) setItems(rows.sort((a, b) => b.at - a.at));
      }).catch(() => { if (alive) toast("Couldn’t refresh history", "info"); });
    };
    void import("@tauri-apps/api/event")
      .then(({ listen }) => listen("aethr://history-changed", refresh))
      .then((off) => {
        if (alive) unsubscribe = off;
        else off();
      });
    window.addEventListener("focus", refresh);
    return () => {
      alive = false;
      unsubscribe?.();
      window.removeEventListener("focus", refresh);
    };
  }, [toast]);

  React.useEffect(() => {
    if (!confirmClear) return;
    const t = window.setTimeout(() => setConfirmClear(false), 4200);
    return () => window.clearTimeout(t);
  }, [confirmClear]);

  React.useEffect(() => {
    if (!confirmDeleteId) return;
    const t = window.setTimeout(() => setConfirmDeleteId(null), 4200);
    return () => window.clearTimeout(t);
  }, [confirmDeleteId]);

  // Ctrl+F (or Cmd+F) jumps to history search wherever focus is in the pane.
  React.useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (
        (event.ctrlKey || event.metaKey) &&
        (event.key.toLowerCase() === "f" || event.code === "KeyF")
      ) {
        event.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const present = React.useMemo(() => {
    const seen = new Set<ProfileId>();
    for (const d of items) seen.add(d.profile);
    return Array.from(seen);
  }, [items]);

  const labelFor = React.useCallback(
    (id: ProfileId) => profiles.find((p) => p.id === id)?.label ?? "Generic",
    [profiles]
  );

  const filtered = React.useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter((d) => {
      if (filter !== "all" && d.profile !== filter) return false;
      if (!q) return true;
      return (
        d.raw.toLowerCase().includes(q) ||
        d.final.toLowerCase().includes(q) ||
        d.app.toLowerCase().includes(q) ||
        labelFor(d.profile).toLowerCase().includes(q)
      );
    });
  }, [items, filter, query, labelFor]);

  // Keep a valid selection as the list changes (search, filter, delete).
  React.useEffect(() => {
    if (filtered.length === 0) {
      setSelectedId(null);
      return;
    }
    if (!selectedId || !filtered.some((d) => d.id === selectedId)) {
      setSelectedId(filtered[0].id);
    }
  }, [filtered, selectedId]);

  // Clear an armed delete when the selection changes.
  React.useEffect(() => {
    setConfirmDeleteId(null);
    detailRef.current?.scrollTo({ top: 0 });
  }, [selectedId]);

  const selected = React.useMemo(
    () => filtered.find((d) => d.id === selectedId) ?? null,
    [filtered, selectedId]
  );

  const moveSelection = (delta: number) => {
    if (filtered.length === 0) return;
    const index = filtered.findIndex((d) => d.id === selectedId);
    const next = Math.min(
      filtered.length - 1,
      Math.max(0, (index < 0 ? 0 : index) + delta)
    );
    setSelectedId(filtered[next].id);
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

  const clearHistory = async () => {
    if (!confirmClear) {
      setConfirmClear(true);
      return;
    }
    if (busy) return;
    setBusy(true);
    try {
      await bridge.clearHistory();
      setItems([]);
      setSelectedId(null);
      setConfirmClear(false);
      toast("History deleted");
    } catch {
      toast("Couldn’t delete history", "info");
    } finally {
      setBusy(false);
    }
  };

  const copyFinal = async (d: Dictation) => {
    try {
      await bridge.copy(d.final);
      toast("Copied");
    } catch {
      toast("Couldn’t copy", "info");
    }
  };

  const pasteAgain = async (d: Dictation) => {
    if (pendingRow) return;
    setPendingRow(d.id);
    try {
      await bridge.pasteDictation(d.id);
      toast("Pasted into the active app");
    } catch (error) {
      toast(
        error instanceof Error ? error.message : "Couldn’t paste that dictation",
        "info"
      );
    } finally {
      setPendingRow(null);
    }
  };

  const togglePin = async (d: Dictation) => {
    if (pendingRow) return;
    const pinned = !d.pinned;
    setPendingRow(d.id);
    try {
      await bridge.pinDictation(d.id, pinned);
      // An expired take disappears as soon as its pin is removed.
      setItems((await bridge.listDictations()).sort((a, b) => b.at - a.at));
      toast(pinned ? "Pinned" : "Unpinned");
    } catch {
      toast("Couldn’t update pin", "info");
    } finally {
      setPendingRow(null);
    }
  };

  const removeDictation = async (d: Dictation) => {
    if (confirmDeleteId !== d.id) {
      setConfirmDeleteId(d.id);
      return;
    }
    if (pendingRow) return;
    setPendingRow(d.id);
    try {
      await bridge.deleteDictation(d.id);
      setItems((prev) => {
        const next = prev.filter((x) => x.id !== d.id);
        return next;
      });
      setConfirmDeleteId(null);
      setSelectedId((cur) => {
        if (cur !== d.id) return cur;
        const idx = filtered.findIndex((x) => x.id === d.id);
        const neighbour = filtered[idx + 1] ?? filtered[idx - 1];
        return neighbour?.id ?? null;
      });
      toast("Dictation deleted");
    } catch {
      toast("Couldn’t delete dictation", "info");
    } finally {
      setPendingRow(null);
    }
  };

  const hasItems = items.length > 0;

  return (
    <div className="history-root">
      <header className="history-head">
        <div>
          <h1 className="h1">History</h1>
          <p className="history-head__lead">
            Everything you’ve dictated, kept on this machine only.
          </p>
        </div>
        <div className="row" style={{ gap: 6, flexShrink: 0 }}>
          <Button
            variant="ghost"
            size="sm"
            onClick={exportHistory}
            disabled={!hasItems}
          >
            Export
          </Button>
          <Button
            variant="danger"
            size="sm"
            onClick={clearHistory}
            disabled={!hasItems || busy}
            style={{ minWidth: confirmClear ? 152 : 68 }}
          >
            {confirmClear ? "Tap again to delete" : "Clear"}
          </Button>
        </div>
      </header>

      {loaded && !hasItems ? (
        <EmptyState
          icon={<Clock3 size={19} />}
          title="Nothing yet"
          body="Your dictations will appear here. They never leave this machine."
        />
      ) : (
        <div
          className="history-split"
          onKeyDown={(event) => {
            if (event.key === "ArrowDown") {
              event.preventDefault();
              moveSelection(1);
            } else if (event.key === "ArrowUp") {
              event.preventDefault();
              moveSelection(-1);
            }
          }}
        >
          <aside className="history-list" aria-label="Dictations">
            <div className="history-search">
              <Search size={15} aria-hidden />
              <Input
                ref={searchRef}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Escape") {
                    e.preventDefault();
                    if (query) setQuery("");
                    else e.currentTarget.blur();
                  }
                }}
                placeholder="Search dictations"
                aria-label="Search history"
              />
            </div>

            {present.length > 1 && (
              <div
                className="history-filters"
                role="group"
                aria-label="Filter by profile"
              >
                <FilterChip
                  active={filter === "all"}
                  onClick={() => setFilter("all")}
                >
                  All
                </FilterChip>
                {present.map((id) => (
                  <FilterChip
                    key={id}
                    active={filter === id}
                    onClick={() => setFilter(id)}
                  >
                    {labelFor(id)}
                  </FilterChip>
                ))}
              </div>
            )}

            <div className="history-items" role="listbox" aria-label="Dictations">
              {filtered.length === 0 ? (
                <div className="history-list__empty">
                  <Search size={16} aria-hidden />
                  <span>Nothing matches</span>
                  <p>Try another word, or switch back to All.</p>
                </div>
              ) : (
                filtered.map((d) => {
                  const active = d.id === selectedId;
                  return (
                    <button
                      key={d.id}
                      type="button"
                      role="option"
                      aria-selected={active}
                      className="history-item"
                      data-selected={active}
                      onClick={() => setSelectedId(d.id)}
                    >
                      <span className="history-item__mark" aria-hidden>
                        {appInitial(d.app)}
                      </span>
                      <span className="history-item__text">
                        <span className="history-item__top">
                          <span className="history-item__app">
                            {d.app} · {labelFor(d.profile)}
                          </span>
                          <span className="history-item__time tnum">
                            {relTime(d.at)}
                          </span>
                        </span>
                        <span className="history-item__snippet">
                          {d.final}
                        </span>
                        {d.pinned && (
                          <span className="history-item__pin">
                            <Pin size={11} fill="currentColor" /> Pinned
                          </span>
                        )}
                      </span>
                    </button>
                  );
                })
              )}
            </div>
          </aside>

          <div className="history-detail" ref={detailRef}>
            {selected ? (
              <>
                <div className="history-detail__head">
                  <div className="history-detail__id">
                    <span className="app-dot" aria-hidden>
                      {appInitial(selected.app)}
                    </span>
                    <div className="history-detail__titles">
                      <div className="history-detail__app">
                        {selected.app}
                      </div>
                      <div className="history-detail__sub">
                        {labelFor(selected.profile)} · {fullDate(selected.at)}
                      </div>
                    </div>
                  </div>
                  <div className="history-detail__actions">
                    {confirmDeleteId === selected.id ? (
                      <>
                        <Button
                          variant="danger"
                          size="sm"
                          disabled={pendingRow === selected.id}
                          onClick={() => void removeDictation(selected)}
                        >
                          Delete?
                        </Button>
                        <Button
                          variant="ghost"
                          size="sm"
                          onClick={() => setConfirmDeleteId(null)}
                        >
                          Keep
                        </Button>
                      </>
                    ) : (
                      <>
                        <IconButton
                          title={selected.pinned ? "Unpin" : "Pin"}
                          aria-label={selected.pinned ? "Unpin" : "Pin"}
                          disabled={pendingRow === selected.id}
                          onClick={() => void togglePin(selected)}
                          style={{
                            color: selected.pinned
                              ? "var(--apricot)"
                              : undefined,
                          }}
                        >
                          {selected.pinned ? (
                            <PinOff size={15} />
                          ) : (
                            <Pin size={15} />
                          )}
                        </IconButton>
                        <IconButton
                          title="Delete dictation"
                          aria-label="Delete dictation"
                          disabled={pendingRow === selected.id}
                          onClick={() => void removeDictation(selected)}
                        >
                          <Trash2 size={15} />
                        </IconButton>
                      </>
                    )}
                  </div>
                </div>

                <div className="history-detail__body">
                  <p className="history-final selectable">
                    {selected.final}
                  </p>

                  <div className="history-final-actions">
                    <Button
                      variant="secondary"
                      size="sm"
                      disabled={
                        pendingRow === selected.id || !selected.final.trim()
                      }
                      onClick={() => void pasteAgain(selected)}
                      title="Hides Settings, then inserts this dictation into your previous app"
                    >
                      <ClipboardPaste size={14} />
                      Paste again
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => void copyFinal(selected)}
                    >
                      <Copy size={14} />
                      Copy
                    </Button>
                  </div>

                  {selected.fixes.length > 0 && (
                    <div className="row wrap" style={{ gap: 6, marginTop: 14 }}>
                      {selected.fixes.map((f, i) => (
                        <FixChip
                          key={`${selected.id}-${f.kind}-${f.label}-${i}`}
                          fix={f}
                        />
                      ))}
                    </div>
                  )}

                  <dl className="history-facts">
                    <div>
                      <dt>Duration</dt>
                      <dd className="tnum">
                        {(selected.durationMs / 1000).toFixed(1)} s
                      </dd>
                    </div>
                    <div>
                      <dt>Latency</dt>
                      <dd className="tnum">{selected.latencyMs} ms</dd>
                    </div>
                    <div>
                      <dt>Words</dt>
                      <dd className="tnum">{selected.words}</dd>
                    </div>
                    <div>
                      <dt>Recogniser</dt>
                      <dd>{engineLabel(selected.engine)}</dd>
                    </div>
                  </dl>

                  <section className="history-section">
                    <h2 className="history-section__label">You said</h2>
                    <p className="history-raw selectable">{selected.raw}</p>
                  </section>

                  <section className="history-section">
                    <h2 className="history-section__label">
                      What Aethr changed
                    </h2>
                    {selected.fixes.length === 0 ? (
                      <p className="history-raw">
                        No rules changed this take. It was already clean.
                      </p>
                    ) : (
                      <ol className="history-steps">
                        {selected.fixes.map((f, i) => (
                          <li key={`${f.kind}-${f.label}-${i}`}>
                            <span
                              className="history-steps__dot"
                              data-kind={f.kind}
                              aria-hidden
                            />
                            <div>
                              <span className="history-steps__label">
                                {f.label}
                              </span>
                              <p>{f.detail}</p>
                            </div>
                          </li>
                        ))}
                      </ol>
                    )}
                  </section>

                  <p className="history-detail__hint">
                    <strong>Paste again</strong> hides Settings and inserts this
                    dictation into the app you came from. Press{" "}
                    <kbd className="kbd">Ctrl</kbd>{" "}
                    <kbd className="kbd">Alt</kbd>{" "}
                    <kbd className="kbd">V</kbd> in any app for your newest
                    take. History stays private to this PC.
                  </p>
                </div>
              </>
            ) : (
              <div className="history-detail__empty">
                <p>Pick a dictation to see what you said and what Aethr wrote.</p>
              </div>
            )}
          </div>
        </div>
      )}

      {hasItems && (
        <footer className="history-foot">
          <span>
            {settings
              ? settings.retentionDays === 0
                ? "Kept until you delete it."
                : `Unpinned takes are kept for ${settings.retentionDays} days.`
              : "Kept on this machine only."}
          </span>
          <button
            type="button"
            className="history-foot__link"
            onClick={goToRetention}
          >
            Change in General
          </button>
        </footer>
      )}
    </div>
  );
}
