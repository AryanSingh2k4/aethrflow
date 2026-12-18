import * as React from "react";
import {
  AppWindow,
  Boxes,
  Clock3,
  FolderOpen,
  House,
  Info,
  Layers,
  Moon,
  Search,
  ShieldCheck,
  SlidersHorizontal,
  SpellCheck,
  Zap,
} from "lucide-react";

import { bridge } from "@/lib/api";

type Group = "Go to" | "Settings" | "Actions";

interface Entry {
  id: string;
  group: Group;
  label: string;
  hint?: string;
  keywords: string;
  pane?: string;
  anchor?: string;
  action?: "theme" | "copyData" | "modelsFolder";
  icon: React.ElementType;
}

const ENTRIES: Entry[] = [
  // Panes
  { id: "pane-home", group: "Go to", label: "Home", hint: "Overview", keywords: "start dashboard stats recent", pane: "home", icon: House },
  { id: "pane-history", group: "Go to", label: "History", hint: "Past dictations", keywords: "dictations transcript search export", pane: "history", icon: Clock3 },
  { id: "pane-general", group: "Go to", label: "General", hint: "Trigger, mic, theme, privacy", keywords: "settings listening microphone theme", pane: "general", icon: SlidersHorizontal },
  { id: "pane-profiles", group: "Go to", label: "Profiles", hint: "Output rules per app", keywords: "output formatting text replacement rules", pane: "profiles", icon: Layers },
  { id: "pane-apps", group: "Go to", label: "Apps", hint: "Per-app overrides", keywords: "applications overrides detected", pane: "apps", icon: AppWindow },
  { id: "pane-vocabulary", group: "Go to", label: "Vocabulary", hint: "Names and terms", keywords: "dictionary names words spelling", pane: "vocabulary", icon: SpellCheck },
  { id: "pane-snippets", group: "Go to", label: "Snippets", hint: "Spoken expansions", keywords: "text expansion shortcuts trigger", pane: "snippets", icon: Zap },
  { id: "pane-models", group: "Go to", label: "Models", hint: "Whisper and recognisers", keywords: "whisper download speech recognizer", pane: "models", icon: Boxes },
  { id: "pane-privacy", group: "Go to", label: "Privacy", hint: "Data and deletion", keywords: "delete everything data folder offline", pane: "privacy", icon: ShieldCheck },
  { id: "pane-about", group: "Go to", label: "About", hint: "Version and credits", keywords: "version updates licence", pane: "about", icon: Info },

  // Settings rows
  { id: "set-trigger", group: "Settings", label: "Caps Lock trigger", hint: "General", keywords: "shortcut hold double-tap hands-free push to talk", pane: "general", anchor: "speaking", icon: SlidersHorizontal },
  { id: "set-paste-last", group: "Settings", label: "Paste last dictation shortcut", hint: "General · Ctrl+Alt+V", keywords: "ctrl alt v repeat again paste", pane: "general", anchor: "behaviour", icon: SlidersHorizontal },
  { id: "set-login", group: "Settings", label: "Launch at login", hint: "General", keywords: "startup windows boot sound cue", pane: "general", anchor: "behaviour", icon: SlidersHorizontal },
  { id: "set-insert", group: "Settings", label: "Insert text: type or paste", hint: "General", keywords: "injection clipboard typing", pane: "general", anchor: "behaviour", icon: SlidersHorizontal },
  { id: "set-mic", group: "Settings", label: "Microphone and input level", hint: "General", keywords: "device test mute audio", pane: "general", anchor: "microphone", icon: SlidersHorizontal },
  { id: "set-theme", group: "Settings", label: "Theme: dark, light or system", hint: "General", keywords: "appearance dark light system ink paper", pane: "general", anchor: "appearance", icon: SlidersHorizontal },
  { id: "set-retention", group: "Settings", label: "History retention", hint: "General", keywords: "keep history days delete after privacy", pane: "general", anchor: "privacy", icon: SlidersHorizontal },
  { id: "set-try", group: "Settings", label: "Try the output rules", hint: "Profiles", keywords: "preview test output cleaning rules sample", pane: "profiles", anchor: "try", icon: Layers },
  { id: "set-profiles", group: "Settings", label: "Profile toggles", hint: "Profiles", keywords: "capitals punctuation numbers fillers code commands", pane: "profiles", anchor: "profiles", icon: Layers },

  // Actions
  { id: "act-theme", group: "Actions", label: "Switch between dark and light", keywords: "theme toggle appearance", action: "theme", icon: Moon },
  { id: "act-copy-data", group: "Actions", label: "Copy data folder path", keywords: "appdata directory history file location", action: "copyData", icon: FolderOpen },
  { id: "act-models-folder", group: "Actions", label: "Open models folder", keywords: "downloads files whisper", action: "modelsFolder", icon: Boxes },
];

const GROUPS: Group[] = ["Go to", "Settings", "Actions"];

export function CommandPalette({
  open,
  onClose,
  onNavigate,
  onToggleTheme,
  onToast,
}: {
  open: boolean;
  onClose: () => void;
  onNavigate: (pane: string, anchor?: string) => void;
  onToggleTheme: () => void;
  onToast: (message: string, tone?: "info") => void;
}) {
  const [query, setQuery] = React.useState("");
  const [active, setActive] = React.useState(0);
  const inputRef = React.useRef<HTMLInputElement | null>(null);
  const listRef = React.useRef<HTMLDivElement | null>(null);
  const dialogRef = React.useRef<HTMLDivElement | null>(null);

  React.useEffect(() => {
    if (!open) return;
    setQuery("");
    setActive(0);
    const t = window.setTimeout(() => inputRef.current?.focus(), 0);
    return () => window.clearTimeout(t);
  }, [open]);

  // Esc closes from anywhere, and Tab stays inside the dialog.
  React.useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
        return;
      }
      if (event.key !== "Tab") return;
      const dialog = dialogRef.current;
      if (!dialog) return;
      const focusables = Array.from(
        dialog.querySelectorAll<HTMLElement>("input, button:not([disabled])")
      );
      if (focusables.length === 0) {
        event.preventDefault();
        return;
      }
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      const current = document.activeElement as HTMLElement | null;
      const inside = current !== null && dialog.contains(current);
      if (event.shiftKey) {
        if (!inside || current === first || current === dialog) {
          event.preventDefault();
          last.focus();
        }
      } else if (!inside || current === last) {
        event.preventDefault();
        first.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  const results = React.useMemo(() => {
    const tokens = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
    return ENTRIES.filter((entry) => {
      if (tokens.length === 0) return true;
      const hay = `${entry.label} ${entry.hint ?? ""} ${entry.group} ${entry.keywords}`.toLowerCase();
      return tokens.every((token) => hay.includes(token));
    });
  }, [query]);

  const flat = results;

  React.useEffect(() => {
    setActive((cur) => Math.min(Math.max(cur, 0), Math.max(flat.length - 1, 0)));
  }, [flat.length]);

  React.useEffect(() => {
    const el = listRef.current?.querySelector<HTMLElement>(
      `[data-index="${active}"]`
    );
    el?.scrollIntoView({ block: "nearest" });
  }, [active]);

  const run = React.useCallback(
    (entry: Entry) => {
      onClose();
      if (entry.pane) {
        onNavigate(entry.pane, entry.anchor);
        return;
      }
      if (entry.action === "theme") {
        onToggleTheme();
        return;
      }
      if (entry.action === "copyData") {
        void (async () => {
          try {
            const dir = await bridge.dataDir();
            await bridge.copy(dir);
            onToast(`Copied ${dir}`);
          } catch {
            onToast("Couldn’t copy the data folder path", "info");
          }
        })();
        return;
      }
      if (entry.action === "modelsFolder") {
        void bridge
          .openModelsFolder()
          .then(() => onToast("Opened models folder"))
          .catch(() => onToast("Couldn’t open the models folder", "info"));
      }
    },
    [onClose, onNavigate, onToast, onToggleTheme]
  );

  if (!open) return null;

  const onKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      if (flat.length > 0) setActive((cur) => (cur + 1) % flat.length);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      if (flat.length > 0) setActive((cur) => (cur - 1 + flat.length) % flat.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      const entry = flat[active];
      if (entry) run(entry);
    }
  };

  let cursor = -1;

  return (
    <div
      className="palette-scrim"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        className="palette"
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-label="Search settings and actions"
        onKeyDown={onKeyDown}
      >
        <div className="palette__input-row">
          <Search size={17} aria-hidden />
          <input
            ref={inputRef}
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setActive(0);
            }}
            placeholder="Search settings and actions"
            aria-label="Search settings and actions"
            autoComplete="off"
            spellCheck={false}
          />
          <span className="palette__esc">
            <kbd className="kbd">Esc</kbd>
          </span>
        </div>

        <div className="palette__results" ref={listRef}>
          {flat.length === 0 ? (
            <div className="palette__empty">
              <Search size={16} aria-hidden />
              <span>No settings match “{query.trim()}”</span>
            </div>
          ) : (
            GROUPS.map((group) => {
              const rows = flat.filter((entry) => entry.group === group);
              if (rows.length === 0) return null;
              return (
                <div key={group} className="palette__group">
                  <div className="palette__group-label">{group}</div>
                  {rows.map((entry) => {
                    cursor += 1;
                    const index = cursor;
                    const Icon = entry.icon;
                    const isActive = index === active;
                    return (
                      <button
                        key={entry.id}
                        type="button"
                        className="palette__row"
                        data-index={index}
                        data-active={isActive}
                        onMouseMove={() => {
                          if (!isActive) setActive(index);
                        }}
                        onFocus={() => {
                          if (!isActive) setActive(index);
                        }}
                        onClick={() => run(entry)}
                      >
                        <Icon size={16} aria-hidden />
                        <span className="palette__label">{entry.label}</span>
                        {entry.hint && (
                          <span className="palette__hint">{entry.hint}</span>
                        )}
                      </button>
                    );
                  })}
                </div>
              );
            })
          )}
        </div>

        <div className="palette__foot">
          <span>
            <kbd className="kbd">↑</kbd> <kbd className="kbd">↓</kbd> move
          </span>
          <span>
            <kbd className="kbd">↵</kbd> open
          </span>
          <span>
            <kbd className="kbd">Esc</kbd> close
          </span>
        </div>
      </div>
    </div>
  );
}

export type { Entry as PaletteEntry };
