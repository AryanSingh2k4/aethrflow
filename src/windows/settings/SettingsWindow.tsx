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
  ShieldCheck,
  SlidersHorizontal,
  SpellCheck,
  Square,
  Sun,
  X,
  Zap,
} from "lucide-react";

import "./settings.css";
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
  const toast = useToast();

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
    if (!bridge.isTauri) return;
    let alive = true;
    let off: (() => void) | undefined;

    void import("@tauri-apps/api/event")
      .then(({ listen }) =>
        listen("aethr://settings-changed", () => readTheme())
      )
      .then((unlisten) => {
        if (alive) off = unlisten;
        else unlisten();
      })
      .catch(() => {});

    return () => {
      alive = false;
      off?.();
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
    let off: (() => void) | undefined;
    let cancelled = false;

    import("@tauri-apps/api/event")
      .then(({ listen }) =>
        listen<string>("aethr://hotkey-error", (event) => toast(event.payload))
      )
      .then((unlisten) => {
        if (cancelled) unlisten();
        else off = unlisten;
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      off?.();
    };
  }, [toast]);

  const go = React.useCallback((id: PaneId) => {
    window.location.hash = `#/${id}`;
    setPane(id);
  }, []);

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
      /* the theme switch is cosmetic; never block on it */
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
          <div className="pane" key={pane}>
            <div className="pane__inner pane-enter">
              <View />
            </div>
          </div>
        </main>
      </div>
    </div>
  );
}

export type { PaneId };
