import * as React from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ChevronDown,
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

const EASE = [0.22, 1, 0.36, 1] as const;

function appInitial(app: string): string {
  return app.trim().charAt(0).toUpperCase() || "A";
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
      className="chip"
      onClick={onClick}
      aria-pressed={active}
      style={{
        cursor: "pointer",
        borderColor: active ? "var(--oxblood)" : "var(--line)",
        color: active ? "var(--oxblood)" : "var(--text-secondary)",
      }}
    >
      {children}
    </button>
  );
}

export function HistoryView() {
  const toast = useToast();
  const [items, setItems] = React.useState<Dictation[]>([]);
  const [profiles, setProfiles] = React.useState<Profile[]>([]);
  const [settings, setSettings] = React.useState<Settings | null>(null);
  const [query, setQuery] = React.useState("");
  const [filter, setFilter] = React.useState<ProfileId | "all">("all");
  const [openId, setOpenId] = React.useState<string | null>(null);
  const [confirmClear, setConfirmClear] = React.useState(false);
  const [busy, setBusy] = React.useState(false);
  const [pendingRow, setPendingRow] = React.useState<string | null>(null);

  React.useEffect(() => {
    let alive = true;
    Promise.all([
      bridge.listDictations(),
      bridge.getProfiles(),
      bridge.getSettings(),
    ])
      .then(([ds, ps, s]) => {
        if (!alive) return;
        setItems([...ds].sort((a, b) => b.at - a.at));
        setProfiles(ps);
        setSettings(s);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  React.useEffect(() => {
    if (!confirmClear) return;
    const t = window.setTimeout(() => setConfirmClear(false), 4200);
    return () => window.clearTimeout(t);
  }, [confirmClear]);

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
        d.app.toLowerCase().includes(q)
      );
    });
  }, [items, filter, query]);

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
      setOpenId(null);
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

  const togglePin = async (d: Dictation) => {
    if (pendingRow) return;
    const pinned = !d.pinned;
    setPendingRow(d.id);
    try {
      await bridge.pinDictation(d.id, pinned);
      setItems((prev) =>
        prev.map((x) => (x.id === d.id ? { ...x, pinned } : x))
      );
      toast(pinned ? "Pinned" : "Unpinned");
    } catch {
      toast("Couldn’t update pin", "info");
    } finally {
      setPendingRow(null);
    }
  };

  const removeDictation = async (d: Dictation) => {
    if (pendingRow) return;
    setPendingRow(d.id);
    try {
      await bridge.deleteDictation(d.id);
      setItems((prev) => prev.filter((x) => x.id !== d.id));
      setOpenId((cur) => (cur === d.id ? null : cur));
      toast("Dictation deleted");
    } catch {
      toast("Couldn’t delete dictation", "info");
    } finally {
      setPendingRow(null);
    }
  };

  const hasItems = items.length > 0;

  return (
    <div>
      <header style={{ marginBottom: 28 }}>
        <div
          className="row between"
          style={{ alignItems: "flex-end", gap: 16 }}
        >
          <h1 className="h1">History</h1>
          <div
            className="row"
            style={{ gap: 4, paddingBottom: 4, flexShrink: 0 }}
          >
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
        </div>
        <p
          className="muted"
          style={{
            fontSize: 15,
            lineHeight: 1.55,
            marginTop: 10,
            maxWidth: "52ch",
          }}
        >
          Everything you’ve dictated, kept on this machine only.
        </p>
      </header>

      {hasItems && (
        <>
          <div style={{ position: "relative", marginBottom: 12 }}>
            <Search
              size={15}
              aria-hidden
              style={{
                position: "absolute",
                left: 13,
                top: 13,
                color: "var(--text-tertiary)",
                pointerEvents: "none",
              }}
            />
            <Input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search what you said, or an app"
              aria-label="Search history"
              style={{ paddingLeft: 36 }}
            />
          </div>

          <div
            className="row wrap"
            style={{ gap: 6, marginBottom: 20 }}
            role="group"
            aria-label="Filter by profile"
          >
            <FilterChip active={filter === "all"} onClick={() => setFilter("all")}>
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
        </>
      )}

      {!hasItems ? (
        <EmptyState
          icon={<Clock3 size={19} />}
          title="Nothing yet"
          body="Your dictations will appear here. They never leave this machine."
        />
      ) : filtered.length === 0 ? (
        <EmptyState
          icon={<Search size={19} />}
          title="Nothing matches"
          body="Try a different word, or switch back to All."
        />
      ) : (
        <div className="list">
          {filtered.map((d, i) => {
            const open = openId === d.id;
            const fixCount = d.fixes.length;
            const fixLabel =
              fixCount === 0
                ? "no fixes"
                : `${fixCount} ${fixCount === 1 ? "fix" : "fixes"}`;

            return (
              <motion.div
                key={d.id}
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -4 }}
                transition={{
                  delay: Math.min(i, 8) * 0.035,
                  duration: 0.3,
                  ease: EASE,
                }}
              >
                <div
                  className="list-row"
                  role="button"
                  tabIndex={0}
                  aria-expanded={open}
                  onClick={() => setOpenId(open ? null : d.id)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      setOpenId(open ? null : d.id);
                    }
                  }}
                  style={{
                    alignItems: "flex-start",
                    gap: 16,
                    padding: "22px 0",
                    cursor: "pointer",
                  }}
                >
                  <span className="app-dot" style={{ marginTop: 2 }}>
                    {appInitial(d.app)}
                  </span>

                  <div className="col grow" style={{ gap: 7, minWidth: 0 }}>
                    <div
                      className="row between"
                      style={{ gap: 16, minWidth: 0 }}
                    >
                      <div
                        className="row"
                        style={{
                          gap: 8,
                          minWidth: 0,
                          overflow: "hidden",
                        }}
                      >
                        <span
                          style={{
                            fontSize: 15,
                            fontWeight: 600,
                            color: "var(--text-strong)",
                            whiteSpace: "nowrap",
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                          }}
                        >
                          {d.app}
                        </span>
                        {d.pinned && (
                          <span
                            title="Pinned"
                            aria-label="Pinned"
                            style={{
                              display: "inline-flex",
                              flexShrink: 0,
                              color: "var(--oxblood)",
                            }}
                          >
                            <Pin size={13} fill="currentColor" />
                          </span>
                        )}
                        <span
                          style={{
                            fontSize: 14,
                            color: "var(--text-secondary)",
                            whiteSpace: "nowrap",
                            flexShrink: 0,
                          }}
                        >
                          {labelFor(d.profile)} · {relTime(d.at)}
                        </span>
                      </div>

                      <div
                        className="row"
                        style={{
                          flexShrink: 0,
                          gap: 14,
                          alignItems: "center",
                        }}
                      >
                        <span
                          className="mono"
                          style={{
                            color: "var(--text-tertiary)",
                            minWidth: 46,
                            textAlign: "right",
                          }}
                        >
                          {d.latencyMs}ms
                        </span>
                        <span
                          style={{
                            fontSize: 13,
                            color: "var(--text-tertiary)",
                            minWidth: 54,
                            textAlign: "right",
                          }}
                        >
                          {fixLabel}
                        </span>
                        <motion.span
                          aria-hidden
                          animate={{ rotate: open ? 180 : 0 }}
                          transition={{ duration: 0.22, ease: EASE }}
                          style={{
                            display: "grid",
                            placeItems: "center",
                            color: "var(--text-tertiary)",
                          }}
                        >
                          <ChevronDown size={15} />
                        </motion.span>
                      </div>
                    </div>

                    <p
                      style={{
                        fontFamily: "var(--font-sans)", fontSize: 15,
                        lineHeight: 1.42,
                        color: "var(--text-strong)",
                        display: "-webkit-box",
                        WebkitLineClamp: 2,
                        WebkitBoxOrient: "vertical",
                        overflow: "hidden",
                      }}
                    >
                      {d.final}
                    </p>
                  </div>
                </div>

                <AnimatePresence initial={false}>
                  {open && (
                    <motion.div
                      key="detail"
                      initial={{ height: 0, opacity: 0 }}
                      animate={{ height: "auto", opacity: 1 }}
                      exit={{ height: 0, opacity: 0 }}
                      transition={{ duration: 0.28, ease: EASE }}
                      style={{ overflow: "hidden" }}
                    >
                      <div style={{ padding: "0 0 24px 50px" }}>
                        <div
                          style={{
                            display: "grid",
                            gridTemplateColumns:
                              "minmax(0, 1fr) minmax(0, 1.15fr)",
                            gap: 28,
                          }}
                        >
                          <div style={{ minWidth: 0 }}>
                            <span className="eyebrow">You said</span>
                            <p
                              style={{
                                marginTop: 8,
                                fontSize: 15,
                                lineHeight: 1.6,
                                color: "var(--text-secondary)",
                                whiteSpace: "pre-wrap",
                                wordBreak: "break-word",
                              }}
                            >
                              {d.raw}
                            </p>
                          </div>

                          <div style={{ minWidth: 0 }}>
                            <div
                              className="row between"
                              style={{ gap: 8, alignItems: "center" }}
                            >
                              <span className="eyebrow">Aethr wrote</span>
                              <div
                                className="row"
                                style={{ gap: 2, alignItems: "center" }}
                              >
                                <IconButton
                                  title={d.pinned ? "Unpin" : "Pin"}
                                  aria-label={d.pinned ? "Unpin" : "Pin"}
                                  disabled={pendingRow === d.id}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    void togglePin(d);
                                  }}
                                  onKeyDown={(e) => e.stopPropagation()}
                                  style={{
                                    width: 28,
                                    height: 28,
                                    color: d.pinned
                                      ? "var(--oxblood)"
                                      : undefined,
                                  }}
                                >
                                  {d.pinned ? (
                                    <PinOff size={15} />
                                  ) : (
                                    <Pin size={15} />
                                  )}
                                </IconButton>
                                <IconButton
                                  title="Delete dictation"
                                  aria-label="Delete dictation"
                                  disabled={pendingRow === d.id}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    void removeDictation(d);
                                  }}
                                  onKeyDown={(e) => e.stopPropagation()}
                                  style={{ width: 28, height: 28 }}
                                >
                                  <Trash2 size={15} />
                                </IconButton>
                                <IconButton
                                  title="Copy text"
                                  aria-label="Copy text"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    void copyFinal(d);
                                  }}
                                  onKeyDown={(e) => e.stopPropagation()}
                                  style={{
                                    width: 28,
                                    height: 28,
                                    margin: "-5px -6px 0 0",
                                  }}
                                >
                                  <Copy size={15} />
                                </IconButton>
                              </div>
                            </div>
                            <p
                              style={{
                                marginTop: 4,
                                fontFamily: "var(--font-sans)", fontSize: 15,
                                lineHeight: 1.45,
                                color: "var(--text-strong)",
                                whiteSpace: "pre-wrap",
                                wordBreak: "break-word",
                              }}
                            >
                              {d.final}
                            </p>
                          </div>
                        </div>

                        {fixCount > 0 && (
                          <div
                            className="row wrap"
                            style={{ gap: 6, marginTop: 18 }}
                          >
                            {d.fixes.map((f) => (
                              <FixChip
                                key={`${d.id}-${f.kind}-${f.label}`}
                                fix={f}
                              />
                            ))}
                          </div>
                        )}
                      </div>
                    </motion.div>
                  )}
                </AnimatePresence>
              </motion.div>
            );
          })}
        </div>
      )}

      <p
        style={{
          marginTop: 30,
          fontSize: 14,
          lineHeight: 1.6,
          color: "var(--text-secondary)",
          maxWidth: "56ch",
        }}
      >
        {settings
          ? settings.retentionDays === 0
            ? "Kept until you delete it. Change this in General."
            : `Kept for ${settings.retentionDays} days, then deleted. Change this in General.`
          : "Kept on this machine only."}
      </p>
    </div>
  );
}
