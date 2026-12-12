import * as React from "react";
import { ToastProvider } from "@/components/ui/Toast";
import { bridge, currentWindowLabel } from "@/lib/api";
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
    // including the overlay, which is a separate webview.
    let alive = true;
    let offSettings: (() => void) | undefined;

    const applyTheme = () => {
      void bridge
        .getSettings()
        .then((s) => {
          if (!alive) return;
          document.documentElement.dataset.theme =
            s.theme === "ink" ? "dark" : "light";
        })
        .catch(() => {});
    };

    applyTheme();

    if (bridge.isTauri) {
      void import("@tauri-apps/api/event")
        .then(({ listen }) =>
          listen("aethr://settings-changed", () => applyTheme())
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
