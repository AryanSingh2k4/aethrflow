import * as React from "react";
import { ToastProvider } from "@/components/ui/Toast";
import { bridge, currentWindowLabel } from "@/lib/api";
import type { Settings } from "@/lib/types";
import { OverlayWindow } from "@/windows/overlay/OverlayWindow";
import { SettingsWindow } from "@/windows/settings/SettingsWindow";
import { OnboardingWindow } from "@/windows/onboarding/OnboardingWindow";

const label = currentWindowLabel();

export function App() {
  React.useEffect(() => {
    // Window identity is exposed to CSS so the overlay can be genuinely
    // transparent instead of painting a dark rectangle over the user's screen.
    document.documentElement.dataset.win = label;

    // Theme is a document-level concern so every window matches instantly —
    // including the overlay, which is a separate webview. "system" follows the
    // OS preference live, so the raw choice is kept and only resolved here.
    let alive = true;
    let savedTheme: Settings["theme"] = "ink";
    let offSettings: (() => void) | undefined;

    const query = window.matchMedia("(prefers-color-scheme: dark)");

    const apply = () => {
      const resolved =
        savedTheme === "system" ? (query.matches ? "ink" : "paper") : savedTheme;
      document.documentElement.dataset.theme =
        resolved === "ink" ? "dark" : "light";
    };

    const readTheme = () => {
      void bridge
        .getSettings()
        .then((s) => {
          if (!alive) return;
          savedTheme = s.theme;
          apply();
        })
        .catch(() => {});
    };

    readTheme();
    query.addEventListener("change", apply);

    if (bridge.isTauri) {
      void import("@tauri-apps/api/event")
        .then(({ listen }) =>
          listen("aethr://settings-changed", () => readTheme())
        )
        .then((off) => {
          if (alive) offSettings = off;
          else off();
        })
        .catch(() => {});
    }

    // The overlay is a transient surface: no context menu, no selection.
    const stop = (e: Event) => e.preventDefault();
    if (label === "overlay") {
      window.addEventListener("contextmenu", stop);
    }
    return () => {
      alive = false;
      offSettings?.();
      query.removeEventListener("change", apply);
      window.removeEventListener("contextmenu", stop);
    };
  }, []);

  if (label === "overlay") return <OverlayWindow />;

  return (
    <ToastProvider>
      {label === "onboarding" ? <OnboardingWindow /> : <SettingsWindow />}
    </ToastProvider>
  );
}
