import type {
  Dictation,
  MicDevice,
  Profile,
  ProfileId,
  Settings,
  Snippet,
  Stats,
  Term,
} from "./types";
import {
  DEFAULT_PROFILES,
  DEFAULT_SETTINGS,
  MOCK_DICTATIONS,
  MOCK_MICS,
  MOCK_SNIPPETS,
  MOCK_TERMS,
} from "./mock";

const isTauri =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in (window as any);

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke: tauriInvoke } = await import("@tauri-apps/api/core");
  return tauriInvoke<T>(cmd, args);
}

/* ------------------------------------------------------------------ */
/* Browser preview state (also used by `npm run dev` for design work)  */
/* ------------------------------------------------------------------ */

const db = {
  settings: structuredClone(DEFAULT_SETTINGS) as Settings,
  profiles: structuredClone(DEFAULT_PROFILES) as Profile[],
  dictations: structuredClone(MOCK_DICTATIONS) as Dictation[],
  terms: structuredClone(MOCK_TERMS) as Term[],
  snippets: structuredClone(MOCK_SNIPPETS) as Snippet[],
  overrides: new Map<string, ProfileId>(),
  appsCleared: false,
  mics: MOCK_MICS as MicDevice[],
};

function prunePreview() {
  const days = db.settings.retentionDays;
  if (!days) return;
  const cutoff = Date.now() - days * 86_400_000;
  db.dictations = db.dictations.filter((row) => row.pinned || row.at >= cutoff);
}

const uid = () => Math.random().toString(36).slice(2, 10);

/* ------------------------------------------------------------------ */
/* Public bridge                                                       */
/* ------------------------------------------------------------------ */

export const bridge = {
  isTauri,
  isPreview: !isTauri,

  /* ---- settings ---- */
  async onSettingsChanged(callback: () => void): Promise<() => void> {
    if (isTauri) {
      const { listen } = await import("@tauri-apps/api/event");
      return listen("aethr://settings-changed", callback);
    }
    window.addEventListener("aethr-settings-changed", callback);
    return () => window.removeEventListener("aethr-settings-changed", callback);
  },

  async getSettings(): Promise<Settings> {
    if (!isTauri) return structuredClone(db.settings);
    return invoke<Settings>("get_settings");
  },

  async saveSettings(patch: Partial<Settings>): Promise<Settings> {
    if (!isTauri) {
      db.settings = { ...db.settings, ...patch };
      prunePreview();
      window.dispatchEvent(new Event("aethr-settings-changed"));
      return structuredClone(db.settings);
    }
    return invoke<Settings>("save_settings", { patch });
  },

  /* ---- profiles ---- */
  async getProfiles(): Promise<Profile[]> {
    if (!isTauri) return structuredClone(db.profiles);
    return invoke<Profile[]>("get_profiles");
  },

  async updateProfile(id: ProfileId, patch: Partial<Profile>): Promise<Profile[]> {
    if (!isTauri) {
      db.profiles = db.profiles.map((p) => (p.id === id ? { ...p, ...patch } : p));
      return structuredClone(db.profiles);
    }
    return invoke<Profile[]>("update_profile", { id, patch });
  },

  /* ---- history ---- */
  async listDictations(): Promise<Dictation[]> {
    if (!isTauri) {
      prunePreview();
      return structuredClone(db.dictations);
    }
    const rows = await invoke<Dictation[]>("list_dictations");
    // Rust does not store `words` (it is derivable); the UI expects it.
    return rows.map((d) => ({
      ...d,
      words: d.words ?? d.final.split(/\s+/).filter(Boolean).length,
    }));
  },

  async deleteDictation(id: string): Promise<void> {
    if (!isTauri) {
      db.dictations = db.dictations.filter((d) => d.id !== id);
      return;
    }
    return invoke("delete_dictation", { id });
  },

  async pinDictation(id: string, pinned: boolean): Promise<void> {
    if (!isTauri) {
      db.dictations = db.dictations.map((d) => (d.id === id ? { ...d, pinned } : d));
      prunePreview();
      return;
    }
    return invoke("pin_dictation", { id, pinned });
  },

  async clearHistory(): Promise<void> {
    if (!isTauri) {
      db.dictations = [];
      return;
    }
    return invoke("clear_history");
  },

  /** History, dictionary, snippets, app overrides and settings: everything. */
  async deleteEverything(): Promise<void> {
    if (!isTauri) {
      db.dictations = [];
      db.terms = [];
      db.snippets = [];
      db.overrides.clear();
      db.appsCleared = true;
      db.profiles = structuredClone(DEFAULT_PROFILES);
      db.settings = { ...structuredClone(DEFAULT_SETTINGS), launchAtLogin: db.settings.launchAtLogin };
      window.dispatchEvent(new Event("aethr-settings-changed"));
      return;
    }
    return invoke("delete_everything");
  },

  /** Absolute path of the on-disk data folder, for the privacy copy. */
  async dataDir(): Promise<string> {
    if (!isTauri) return "%APPDATA%\\Aethr Flow";
    return invoke<string>("data_dir_path");
  },

  /** Re-hash installed models and return their state. */
  async verifyModels(): Promise<import("./types").ModelStatus[]> {
    if (!isTauri) return this.modelStatus();
    return invoke("model_status");
  },

  async exportHistory(): Promise<string> {
    if (!isTauri) return JSON.stringify(db.dictations, null, 2);
    return invoke<string>("export_history");
  },

  /** Run one sentence through the real rule pipeline for a profile. */
  async previewOutput(
    text: string,
    profile: ProfileId
  ): Promise<import("./types").OutputPreview> {
    if (!isTauri) return previewInBrowser(text, profile);
    return invoke<import("./types").OutputPreview>("preview_output", {
      text,
      profile,
    });
  },

  /** Type an existing dictation again at the cursor (no new history row). */
  async pasteDictation(id?: string): Promise<void> {
    if (!isTauri) {
      throw new Error("Pasting into another app needs the desktop app.");
    }
    return invoke("paste_dictation", { id: id ?? null });
  },

  /* ---- dictionary ---- */
  async listTerms(): Promise<Term[]> {
    if (!isTauri) return structuredClone(db.terms);
    return invoke<Term[]>("list_terms");
  },

  async addTerm(term: string, soundsLike: string[] = []): Promise<Term[]> {
    if (!isTauri) {
      db.terms = [
        { id: uid(), term, soundsLike, uses: 0 },
        ...db.terms,
      ];
      return structuredClone(db.terms);
    }
    return invoke<Term[]>("add_term", { term, soundsLike });
  },

  async removeTerm(id: string): Promise<Term[]> {
    if (!isTauri) {
      db.terms = db.terms.filter((t) => t.id !== id);
      return structuredClone(db.terms);
    }
    return invoke<Term[]>("remove_term", { id });
  },

  /* ---- snippets ---- */
  async listSnippets(): Promise<Snippet[]> {
    if (!isTauri) return structuredClone(db.snippets);
    return invoke<Snippet[]>("list_snippets");
  },

  async addSnippet(trigger: string, expansion: string): Promise<Snippet[]> {
    if (!isTauri) {
      db.snippets = [{ id: uid(), trigger, expansion, uses: 0 }, ...db.snippets];
      return structuredClone(db.snippets);
    }
    return invoke<Snippet[]>("add_snippet", { trigger, expansion });
  },

  async removeSnippet(id: string): Promise<Snippet[]> {
    if (!isTauri) {
      db.snippets = db.snippets.filter((s) => s.id !== id);
      return structuredClone(db.snippets);
    }
    return invoke<Snippet[]>("remove_snippet", { id });
  },

  /* ---- stats & devices ---- */
  async getStats(): Promise<Stats> {
    if (!isTauri) {
      prunePreview();
      const today = new Date();
      today.setHours(0, 0, 0, 0);
      const week = new Date(today);
      week.setDate(today.getDate() - 6);
      const rows = db.dictations;
      const recent = rows.filter((row) => row.at >= week.getTime());
      const wordsWeek = recent.reduce((n, row) => n + row.words, 0);
      const speakingMs = recent.reduce((n, row) => n + row.durationMs, 0);
      const fixes = recent.reduce((n, row) => n + row.fixes.length, 0);
      const days = new Set(rows.map((row) => new Date(row.at).toDateString()));
      const cursor = new Date(today);
      if (!days.has(cursor.toDateString())) cursor.setDate(cursor.getDate() - 1);
      let streakDays = 0;
      while (days.has(cursor.toDateString())) {
        streakDays++;
        cursor.setDate(cursor.getDate() - 1);
      }
      return {
        wordsWeek,
        wordsToday: recent.reduce((n, row) => n + (row.at >= today.getTime() ? row.words : 0), 0),
        timeSavedMin: Math.floor(Math.max(0, wordsWeek / 40 - speakingMs / 60_000)),
        streakDays,
        avgLatencyMs: Math.floor(rows.reduce((n, row) => n + row.latencyMs, 0) / (rows.length || 1)),
        correctionsFixed: rows.reduce((n, row) => n + row.fixes.length, 0),
        acceptanceRate: wordsWeek ? Math.max(0, 1 - fixes / wordsWeek) : 0,
      };
    }
    return invoke<Stats>("get_stats");
  },

  async listMics(): Promise<MicDevice[]> {
    if (!isTauri) return structuredClone(db.mics);
    return invoke<MicDevice[]>("list_mics");
  },

  async hideOverlay(): Promise<void> {
    if (!isTauri) return;
    return invoke("set_overlay_visible", { visible: false });
  },

  /** Match the native overlay window to the phase the webview is showing. */
  async setOverlayPhase(phase: string): Promise<void> {
    if (!isTauri) return;
    return invoke("set_overlay_phase", { phase });
  },

  /** Record ~1.2 s and report the level. */
  async testMic(micId?: string): Promise<{
    peak: number;
    dbfs: number;
    durationMs: number;
    samples: number;
    device: string;
    silent: boolean;
  }> {
    if (!isTauri) {
      return {
        peak: 0.08,
        dbfs: -22,
        durationMs: 1200,
        samples: 19200,
        device: "44100 Hz",
        silent: false,
      };
    }
    return invoke("test_mic", { micId: micId ?? "" });
  },

  /** Live peak level (0..1) emitted while `testMic` is running. */
  async onMicLevel(cb: (level: number) => void): Promise<() => void> {
    if (!isTauri) return async () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<number>("aethr://mic-level", (e) => cb(e.payload));
  },

  async getContext(): Promise<{
    exe: string | null;
    profile: ProfileId;
    elevated: boolean;
  }> {
    if (!isTauri) return { exe: null, profile: "generic", elevated: false };
    return invoke("get_context");
  },

  /* ---- runtime actions ---- */
  async copy(text: string): Promise<void> {
    await navigator.clipboard.writeText(text);
  },

  async setTheme(theme: Settings["theme"]): Promise<void> {
    // `Settings.theme` predates the design language: "ink" is dark, "paper" is
    // light. The CSS keys on the words, not the old names. "system" follows
    // the OS preference at the moment it is applied.
    const prefersDark =
      typeof window !== "undefined" &&
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-color-scheme: dark)").matches;
    const resolved = theme === "system" ? (prefersDark ? "ink" : "paper") : theme;
    document.documentElement.dataset.theme =
      resolved === "ink" ? "dark" : "light";
  },

  async openSettings(pane?: string): Promise<void> {
    if (!isTauri) {
      window.location.hash = `#/${pane ?? "home"}`;
      return;
    }
    return invoke("open_settings", { pane });
  },

  async openUrl(url: string): Promise<void> {
    if (!isTauri) {
      window.open(url, "_blank");
      return;
    }
    return invoke("open_url", { url });
  },

  async quit(): Promise<void> {
    if (!isTauri) return;
    return invoke("quit_app");
  },

  async completeOnboarding(): Promise<void> {
    if (!isTauri) {
      window.location.replace("./#/home");
      return;
    }
    return invoke("complete_onboarding");
  },

  /* ---- dictation runtime ---- */
  async startDictation(): Promise<boolean> {
    if (!isTauri) return false;
    return invoke<boolean>("start_dictation");
  },

  async stopDictation(): Promise<boolean> {
    if (!isTauri) return false;
    return invoke<boolean>("stop_dictation");
  },

  async cancelDictation(): Promise<boolean> {
    if (!isTauri) return false;
    return invoke<boolean>("cancel_dictation");
  },

  async isRecording(): Promise<boolean> {
    if (!isTauri) return false;
    return invoke("is_recording");
  },

  async onDictation(
    cb: (e: import("./types").DictationEvent) => void
  ): Promise<() => void> {
    if (!isTauri) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<import("./types").DictationEvent>("aethr://dictation", (e) =>
      cb(e.payload)
    );
  },

  /* ---- models ---- */
  async modelStatus(): Promise<import("./types").ModelStatus[]> {
    if (!isTauri) {
      return [
        {
          id: "whisper-runtime",
          label: "Whisper engine",
          filename: "whisper-bin-x64.zip",
          installed: false,
          verified: false,
          bytes: 0,
          expectedBytes: 8194445,
          required: true,
        },
        {
          id: "whisper-base.en",
          label: "Whisper Base (English)",
          filename: "ggml-base.en.bin",
          installed: false,
          verified: false,
          bytes: 0,
          expectedBytes: 147964211,
          required: true,
        },
        {
          id: "whisper-small.en",
          label: "Whisper Small (English)",
          filename: "ggml-small.en.bin",
          installed: false,
          verified: false,
          bytes: 0,
          expectedBytes: 487614201,
          required: false,
        },
        {
          id: "whisper-tiny.en",
          label: "Whisper Tiny (English)",
          filename: "ggml-tiny.en.bin",
          installed: false,
          verified: false,
          bytes: 0,
          expectedBytes: 77704715,
          required: false,
        },
        {
          id: "parakeet-tdt-0.6b-v2",
          label: "Parakeet TDT 0.6B v2",
          filename: "parakeet-tdt-0.6b-v2-int8.onnx",
          installed: false,
          verified: false,
          bytes: 0,
          expectedBytes: 631000000,
          required: false,
        },
      ];
    }
    return invoke("model_status");
  },

  async modelRuntime(): Promise<import("./types").ModelRuntime> {
    if (!isTauri) {
      return {
        engine: "windows-speech",
        ready: true,
        whisper: false,
        message:
          "Using the built-in Windows recogniser. Whisper is more accurate — install it in Models.",
      };
    }
    return invoke("model_runtime");
  },

  async downloadModels(): Promise<void> {
    if (!isTauri) return;
    return invoke("download_models");
  },

  async onModelProgress(
    cb: (p: import("./types").ModelProgress) => void
  ): Promise<() => void> {
    if (!isTauri) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<import("./types").ModelProgress>("aethr://model-progress", (e) =>
      cb(e.payload)
    );
  },

  async openModelsFolder(): Promise<void> {
    if (!isTauri) return;
    return invoke("open_models_folder");
  },

  /** Download one model by id — the per-row action in Models. */
  async downloadModel(id: string): Promise<void> {
    if (!isTauri) return;
    return invoke("download_model", { id });
  },

  /* ---- app overrides ---- */
  async knownApps(): Promise<import("./types").KnownApp[]> {
    if (!isTauri) {
      if (db.appsCleared) return [];
      const apps: import("./types").KnownApp[] = [
        {
          exe: "slack",
          profile: "chat",
          lastSeen: Date.now() - 26 * 60_000,
          overridden: false,
        },
        {
          exe: "outlook",
          profile: "email",
          lastSeen: Date.now() - 2 * 3_600_000,
          overridden: false,
        },
        {
          exe: "code",
          profile: "code",
          lastSeen: Date.now() - 5 * 3_600_000,
          overridden: false,
        },
        {
          exe: "obsidian",
          profile: "prose",
          lastSeen: Date.now() - 27 * 3_600_000,
          overridden: false,
        },
        {
          exe: "windowsterminal",
          profile: "terminal",
          lastSeen: Date.now() - 50 * 3_600_000,
          overridden: false,
        },
      ];
      return apps.map((app) => ({
        ...app,
        profile: db.overrides.get(app.exe) ?? app.profile,
        overridden: db.overrides.has(app.exe),
      }));
    }
    return invoke("known_apps");
  },

  async setAppOverride(exe: string, profile: ProfileId | null): Promise<void> {
    if (!isTauri) {
      if (profile) db.overrides.set(exe, profile);
      else db.overrides.delete(exe);
      return;
    }
    return invoke("set_app_override", { exe, profile });
  },

  /** Drop every per-app override so detection applies again. */
  async clearAppOverrides(): Promise<void> {
    if (!isTauri) return db.overrides.clear();
    return invoke("clear_app_overrides");
  },

  /** Simulated dictation for the onboarding "try it" moment and preview. */
  async testDictation(): Promise<{ raw: string; final: string; latencyMs: number }> {
    const raw =
      "so um i think we should actually ship the the beta on friday and uh get feedback before we spend more time on polish";
    const final =
      "I think we should ship the beta on Friday and get feedback before we spend more time on polish.";
    await new Promise((r) => setTimeout(r, 900));
    return { raw, final, latencyMs: 612 };
  },
};

/** Rough browser-only stand-in for `preview_output` (used by `npm run dev`). */
function previewInBrowser(
  raw: string,
  profileId: ProfileId
): import("./types").OutputPreview {
  const profile = db.profiles.find((p) => p.id === profileId) ?? db.profiles[db.profiles.length - 1];
  const fixes: import("./types").Fix[] = [];

  // Match the original text only. Expansions can themselves contain triggers.
  const snippets = db.snippets
    .filter((s) => s.trigger.trim() && s.expansion)
    .sort((a, b) => b.trigger.length - a.trigger.length);
  const word = String.raw`[\p{L}\p{N}_]`;
  const patterns = snippets.map(({ trigger }) => {
    const phrase = trigger.trim().replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const before = /^[\p{L}\p{N}_]/u.test(trigger.trim()) ? `(?<!${word})` : "";
    const after = /[\p{L}\p{N}_]$/u.test(trigger.trim()) ? `(?!${word})` : "";
    return `(${before}${phrase}${after})`;
  });
  const expanded = patterns.length
    ? raw.replace(new RegExp(patterns.join("|"), "giu"), (_, ...groups) => {
        const s = snippets[groups.findIndex((match) => match !== undefined)];
        fixes.push({
          kind: "dictionary",
          label: "1 snippet",
          detail: `“${s.trigger}” expanded`,
        });
        return s.expansion;
      })
    : raw;

  let out = expanded;
  if (profile?.fillers) {
    const before = out;
    out = out.replace(/\b(um|uh|erm|ah)\b[\s,]*/gi, "");
    if (out !== before) {
      fixes.push({ kind: "filler", label: "Fillers removed", detail: "um / uh" });
    }
  }
  if (!profile?.codeConventions && !profile?.structuralCommands) {
    const before = out;
    out = out.replace(/\b(\w+)(\s+\1\b)+/gi, "$1");
    if (out !== before) {
      fixes.push({ kind: "repetition", label: "1 repeat", detail: "repeated word" });
    }
  }
  out = out.replace(/\s+/g, " ").trim();
  if (profile?.autoCaps) {
    out = out.replace(/(^\s*\w|[.!?]\s+\w)/g, (m) => m.toUpperCase());
  }
  if (profile?.autoPunctuation && out && !/[.!?]$/.test(out)) out += ".";
  if (out !== expanded && fixes.length === 0) {
    fixes.push({
      kind: "punctuation",
      label: "Profile rules",
      detail: profile?.label ?? "Generic",
    });
  }
  return { raw, expanded, final: out, fixes };
}

/** Window label tells us which window we're rendering. */
export function currentWindowLabel(): "settings" | "overlay" | "onboarding" {
  if (!isTauri) {
    const q = new URLSearchParams(window.location.search).get("w");
    if (q === "overlay" || q === "onboarding") return q;
    const h = window.location.hash.replace("#/", "");
    if (h === "overlay" || h === "onboarding") return h;
    return "settings";
  }
  // Tauri injects the label synchronously on window.__TAURI_INTERNALS__.
  const label = (window as any).__TAURI_INTERNALS__?.metadata?.currentWindow?.label;
  return (label as any) ?? "settings";
}
