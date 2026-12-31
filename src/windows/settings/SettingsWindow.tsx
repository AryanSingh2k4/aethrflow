import * as React from "react";
import {
  AppWindow,
  Boxes,
  Clock3,
  House,
  Info,
  Layers,
  Minus,
  Moon,
  PanelLeft,
  Power,
  Search,
  ShieldCheck,
  SlidersHorizontal,
  SpellCheck,
  Square,
  Sun,
  X,
  Zap,
} from "lucide-react";

import "./settings.css";
import { CommandPalette } from "./CommandPalette";
import { Wordmark } from "@/components/brand/Logo";
import { bridge } from "@/lib/api";
import type { Settings } from "@/lib/types";
import { useToast } from "@/components/ui/Toast";

import { HomeView } from "./views/HomeView";
import { GeneralView } from "./views/GeneralView";
import { ProfilesView } from "./views/ProfilesView";
import { AppsView } from "./views/AppsView";
import { VocabularyView } from "./views/VocabularyView";
import { SnippetsView } from "./views/SnippetsView";
import { HistoryView } from "./views/HistoryView";
import { PrivacyView } from "./views/PrivacyView";
import { ModelsView } from "./views/ModelsView";
import { AboutView } from "./views/AboutView";

type PaneId =
  | "home"
  | "history"
  | "general"
  | "profiles"
  | "apps"
  | "vocabulary"
  | "snippets"
  | "models"
  | "privacy"
  | "about";

const NAV: {
  group: string;
  items: { id: PaneId; label: string; icon: React.ElementType }[];
}[] = [
  {
    group: "Workspace",
    items: [
      { id: "home", label: "Home", icon: House },
      { id: "history", label: "History", icon: Clock3 },
    ],
  },
  {
    group: "Tuning",
    items: [
      { id: "general", label: "General", icon: SlidersHorizontal },
      { id: "profiles", label: "Profiles", icon: Layers },
      { id: "apps", label: "Apps", icon: AppWindow },
      { id: "vocabulary", label: "Vocabulary", icon: SpellCheck },
      { id: "snippets", label: "Snippets", icon: Zap },
    ],
  },
  {
    group: "Trust",
    items: [
      { id: "models", label: "Models", icon: Boxes },
      { id: "privacy", label: "Privacy", icon: ShieldCheck },
      { id: "about", label: "About", icon: Info },
    ],
  },
];

const VIEWS: Record<PaneId, React.ElementType> = {
  home: HomeView,
  history: HistoryView,
  general: GeneralView,
  profiles: ProfilesView,
  apps: AppsView,
  vocabulary: VocabularyView,
  snippets: SnippetsView,
  models: ModelsView,
  privacy: PrivacyView,
  about: AboutView,
};

function paneFromHash(): PaneId {
  const h = window.location.hash.replace(/^#\/?/, "") as PaneId;
  return (NAV.flatMap((g) => g.items).some((i) => i.id === h) ? h : "home") as PaneId;
}

async function windowAction(action: "min" | "max" | "close") {
  if (!bridge.isTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const w = getCurrentWindow();
  if (action === "min") await w.minimize();
  else if (action === "max") await w.toggleMaximize();
  // Close means "back to the tray", not "destroy the window" — the tray menu
  // has to be able to bring it back.
  else await w.hide();
}

export function SettingsWindow() {
  const [pane, setPane] = React.useState<PaneId>(paneFromHash);
  const [collapsed, setCollapsed] = React.useState<boolean>(
    () => localStorage.getItem("aethr.rail") === "collapsed"
  );
  const [dark, setDark] = React.useState(true);
  const [paletteOpen, setPaletteOpen] = React.useState(false);
  const toast = useToast();
  const paneRef = React.useRef<HTMLDivElement | null>(null);

  const readTheme = React.useCallback(() => {
    bridge
      .getSettings()
      .then((s) => {
        const prefersDark = window.matchMedia(
          "(prefers-color-scheme: dark)"
        ).matches;
        setDark(s.theme === "ink" || (s.theme === "system" && prefersDark));
      })
      .catch(() => {});
  }, []);

  React.useEffect(() => {
    readTheme();
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    query.addEventListener("change", readTheme);
    let alive = true;
    let off: (() => void) | undefined;
    void bridge.onSettingsChanged(readTheme)
      .then((unlisten) => {
        if (alive) off = unlisten;
        else unlisten();
      })
      .catch(() => {});

    return () => {
      alive = false;
      off?.();
      query.removeEventListener("change", readTheme);
    };
  }, [readTheme]);

  React.useEffect(() => {
    const onHash = () => setPane(paneFromHash());
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  // The backend tells us when a hotkey or the keyboard hook could not be
  // installed. Swallowing that is how "nothing happens" becomes a mystery.
  React.useEffect(() => {
    if (!bridge.isTauri) return;
    const subscriptions: (() => void)[] = [];
    let cancelled = false;

    for (const name of ["aethr://hotkey-error", "aethr://storage-error"]) {
      import("@tauri-apps/api/event")
        .then(({ listen }) => listen<string>(name, (event) => toast(event.payload)))
        .then((off) => {
          if (cancelled) off();
          else subscriptions.push(off);
        })
        .catch(() => {});
    }
    return () => {
      cancelled = true;
      subscriptions.forEach((off) => off());
    };
  }, [toast]);

  // Ctrl+K / Cmd+K opens the settings and actions search, as in Hex.
  React.useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (
        (event.ctrlKey || event.metaKey) &&
        (event.key.toLowerCase() === "k" || event.code === "KeyK")
      ) {
        event.preventDefault();
        setPaletteOpen((open) => !open);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const flashTarget = React.useCallback((anchor?: string) => {
    if (anchor) {
      const el = paneRef.current?.querySelector<HTMLElement>(
        `[data-find="${anchor}"]`
      );
      if (el) {
        el.scrollIntoView({ behavior: "smooth", block: "start" });
        el.classList.add("find-flash");
        window.setTimeout(() => el.classList.remove("find-flash"), 1400);
        return;
      }
    }
    paneRef.current?.scrollTo({ top: 0 });
  }, []);

  const go = React.useCallback(
    (id: string) => {
      const next = id as PaneId;
      window.location.hash = `#/${next}`;
      setPane(next);
    },
    []
  );

  const goTo = React.useCallback(
    (id: string, anchor?: string) => {
      const next = id as PaneId;
      window.location.hash = `#/${next}`;
      setPane(next);
      // Wait for the pane to mount before scrolling to the setting row.
      window.setTimeout(() => flashTarget(anchor), 90);
    },
    [flashTarget]
  );

  const toggleRail = () => {
    setCollapsed((prev) => {
      const next = !prev;
      localStorage.setItem("aethr.rail", next ? "collapsed" : "open");
      return next;
    });
  };

  const toggleTheme = async () => {
    const next: Settings["theme"] = dark ? "paper" : "ink";
    setDark(!dark);
    try {
      await bridge.saveSettings({ theme: next });
      await bridge.setTheme(next);
    } catch {
      readTheme();
      toast("Couldn’t save that theme.", "info");
    }
  };

  const View = VIEWS[pane];

  return (
    <div className="win">
      <header className="topbar">
        <div className="topbar__left">
          <button
            className="icon-action"
            onClick={toggleRail}
            aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
            title={collapsed ? "Expand sidebar" : "Collapse sidebar"}
          >
            <PanelLeft />
          </button>
          {!collapsed && <Wordmark height={20} />}
        </div>

        <div className="topbar__spacer" />

        <div className="topbar__actions">
          <button
            className="topbar-search"
            onClick={() => setPaletteOpen(true)}
            aria-label="Search settings and actions"
            title="Search settings and actions (Ctrl+K)"
          >
            <Search />
            <span>Search</span>
            <span className="topbar-search__keys" aria-hidden>
              <kbd className="kbd">Ctrl</kbd>
              <kbd className="kbd">K</kbd>
            </span>
          </button>
          <button
            className="icon-action"
            onClick={() => void toggleTheme()}
            aria-label={dark ? "Switch to light" : "Switch to dark"}
            title={dark ? "Light" : "Dark"}
          >
            {dark ? <Sun /> : <Moon />}
          </button>
          <button
            className="icon-action"
            onClick={() => void bridge.quit()}
            aria-label="Quit Aethr Flow"
            title="Quit Aethr Flow"
          >
            <Power />
          </button>
          <span style={{ width: 8 }} />
          <button className="win-btn" onClick={() => void windowAction("min")} aria-label="Minimise">
            <Minus />
          </button>
          <button className="win-btn" onClick={() => void windowAction("max")} aria-label="Maximise">
            <Square />
          </button>
          <button
            className="win-btn win-btn--close"
            onClick={() => void windowAction("close")}
            aria-label="Close to tray"
            title="Close to tray"
          >
            <X />
          </button>
        </div>
      </header>

      <div className="body">
        <aside className="rail" data-collapsed={collapsed}>
          <nav className="rail__nav">
            {NAV.map((group) => (
              <React.Fragment key={group.group}>
                <div className="rail__group">{group.group}</div>
                {group.items.map((item) => {
                  const active = item.id === pane;
                  const Icon = item.icon;
                  return (
                    <button
                      key={item.id}
                      className="nav-item"
                      data-active={active}
                      onClick={() => go(item.id)}
                      title={collapsed ? item.label : undefined}
                    >
                      <Icon />
                      <span>{item.label}</span>
                    </button>
                  );
                })}
              </React.Fragment>
            ))}
          </nav>

          <div className="rail__foot"></div>
        </aside>

        <main className="content">
          <div className="pane" key={pane} data-pane={pane} ref={paneRef}>
            <div className="pane__inner pane-enter">
              <View />
            </div>
          </div>
        </main>
      </div>

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        onNavigate={goTo}
        onToggleTheme={() => void toggleTheme()}
        onToast={toast}
      />
    </div>
  );
}

export type { PaneId };
