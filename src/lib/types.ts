/* Shared model — the contract between the Rust core and the UI. */

export type ProfileId =
  | "chat"
  | "email"
  | "prose"
  | "code"
  | "terminal"
  | "search"
  | "generic";

export type Tone = "formal" | "casual" | "very-casual" | "literal";

export interface Profile {
  id: ProfileId;
  label: string;
  blurb: string;
  apps: string[];
  tone: Tone;
  enabled: boolean;
  autoCaps: boolean;
  autoPunctuation: boolean;
  numberConversion: boolean;
  structuralCommands: boolean;
  codeConventions: boolean;
  fillers: boolean;
}

export type FixKind =
  | "filler"
  | "correction"
  | "repetition"
  | "number"
  | "dictionary"
  | "command"
  | "punctuation";

export interface Fix {
  kind: FixKind;
  label: string;
  detail: string;
}

export interface Dictation {
  id: string;
  at: number;
  raw: string;
  final: string;
  app: string;
  profile: ProfileId;
  durationMs: number;
  latencyMs: number;
  fixes: Fix[];
  words: number;
  /** Recogniser that produced the take; absent on entries from older builds. */
  engine?: string;
  pinned?: boolean;
}

/** Result of the Profiles "Try it" box: the real rules run on one sentence. */
export interface OutputPreview {
  raw: string;
  /** Text after snippet triggers were replaced; equals raw when none matched. */
  expanded: string;
  final: string;
  fixes: Fix[];
}

export type HotkeyMod = "ctrl" | "alt" | "shift" | "win";
export interface Hotkey {
  mods: HotkeyMod[];
  key: string;
}

export interface Settings {
  hotkey: Hotkey;
  mode: "push-to-talk" | "toggle";
  /** Single physical key for push-to-talk, e.g. "RightCtrl", "F8". */
  pttKey: string;
  /** Capture device id; empty means the system default. */
  micId: string;
  launchAtLogin: boolean;
  sound: boolean;
  injection: "type" | "paste";
  theme: "ink" | "paper" | "system";
  retentionDays: 7 | 30 | 90 | 0;
  showOverlayPreviews: boolean;
  autoDictionary: boolean;
  /** beta = free; the app never asks for money in 0.x */
  edition: "beta";
  version: string;
}

export interface Term {
  id: string;
  term: string;
  soundsLike: string[];
  uses: number;
  learned?: boolean;
}

export interface Snippet {
  id: string;
  trigger: string;
  expansion: string;
  uses: number;
}

export interface MicDevice {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface Stats {
  wordsToday: number;
  wordsWeek: number;
  timeSavedMin: number;
  streakDays: number;
  avgLatencyMs: number;
  correctionsFixed: number;
  acceptanceRate: number;
}

/* Overlay state machine, mirrored in Rust. */
export type OverlayPhase =
  | "idle"
  | "recording"
  | "transcribing"
  | "cleaning"
  | "done"
  | "error";

export interface OverlayState {
  phase: OverlayPhase;
  profile: ProfileId;
  elapsedMs: number;
  level: number; // 0..1 mic level
  levels: number[]; // rolling waveform history
  raw?: string;
  final?: string;
  fixes?: Fix[];
  message?: string;
  elevated?: boolean;
}

/* ------------------------------------------------------------------ */
/* Models & apps                                                       */
/* ------------------------------------------------------------------ */

export interface ModelStatus {
  id: string;
  label: string;
  filename: string;
  installed: boolean;
  verified: boolean;
  bytes: number;
  expectedBytes: number;
  required: boolean;
}

export interface ModelRuntime {
  engine: string;
  ready: boolean;
  whisper?: boolean;
  message: string;
}

export interface KnownApp {
  exe: string;
  profile: ProfileId;
  lastSeen: number;
  overridden: boolean;
}

export interface ModelProgress {
  id: string;
  downloaded: number;
  total: number;
}

/** Payload of `aethr://dictation`, emitted by the Rust pipeline. */
export interface DictationEvent {
  phase: "idle" | "recording" | "transcribing" | "cleaning" | "done" | "error";
  profile?: ProfileId;
  app?: string;
  text?: string;
  fixes?: Fix[];
  latencyMs?: number;
  message?: string;
  elevated?: boolean;
}
