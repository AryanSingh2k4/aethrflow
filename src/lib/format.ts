import type { Hotkey } from "./types";

export function relTime(ts: number): string {
  const d = Date.now() - ts;
  const m = Math.round(d / 60_000);
  if (m < 1) return "just now";
  if (m < 60) return `${m}m ago`;
  const h = Math.round(m / 60);
  if (h < 24) return `${h}h ago`;
  const days = Math.round(h / 24);
  if (days === 1) return "yesterday";
  if (days < 7) return `${days}d ago`;
  return new Date(ts).toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
  });
}

export function clock(ms: number): string {
  const s = Math.floor(ms / 1000);
  const m = Math.floor(s / 60);
  return `${m}:${String(s % 60).padStart(2, "0")}`;
}

const MOD_LABEL: Record<string, string> = {
  ctrl: "Ctrl",
  alt: "Alt",
  shift: "Shift",
  win: "Win",
};

export function hotkeyParts(h: Hotkey): string[] {
  return [...h.mods.map((m) => MOD_LABEL[m] ?? m), h.key];
}

export function hotkeyLabel(h: Hotkey): string {
  return hotkeyParts(h).join(" + ");
}

const PTT_LABELS: Record<string, string> = {
  RightCtrl: "Right Ctrl",
  LeftCtrl: "Left Ctrl",
  RightShift: "Right Shift",
  LeftShift: "Left Shift",
  RightAlt: "Right Alt",
  LeftAlt: "Left Alt",
  CapsLock: "Caps Lock",
  Space: "Space",
  Enter: "Enter",
  Tab: "Tab",
};

/**
 * Display name for a single push-to-talk key. `pttKey` is a physical key name
 * ("RightCtrl", "F8"); this is the only place that formats it.
 */
export function pttLabel(key: string): string {
  if (PTT_LABELS[key]) return PTT_LABELS[key];
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(key)) return key;
  if (/^[A-Z0-9]$/.test(key)) return key;
  return key;
}

export function greeting(date = new Date()): string {
  const h = date.getHours();
  if (h < 5) return "Still up";
  if (h < 12) return "Good morning";
  if (h < 17) return "Good afternoon";
  if (h < 22) return "Good evening";
  return "Winding down";
}

export function nf(n: number): string {
  return new Intl.NumberFormat().format(n);
}

export function durationLabel(minutes: number): string {
  if (minutes < 60) return `${minutes}m`;
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m ? `${h}h ${m}m` : `${h}h`;
}

export function initials(name: string): string {
  return name
    .split(/\s+/)
    .slice(0, 2)
    .map((w) => w[0]?.toUpperCase() ?? "")
    .join("");
}
