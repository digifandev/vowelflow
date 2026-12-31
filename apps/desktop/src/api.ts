import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

// A crates/hangtoll-core/src/{settings,pipeline,history}.rs típusainak tükre.
export type FormatMode = "document" | "chat" | "code";
export type HotkeyMode = "pushToTalk" | "toggle";
export type InsertMode = "paste" | "type" | "clipboard";
export type PillPosition = "bottom" | "top";
export type Theme = "dark" | "light" | "system";
export type Phase = "idle" | "recording" | "transcribing" | "formatting" | "done" | "error";

export interface Settings {
  version: number;
  profile: {
    language: string | null;
    format: { enabled: boolean; mode: FormatMode; removeFillers: boolean; voiceCommands: boolean };
    dictionary: { from: string; to: string }[];
    snippets: { trigger: string; text: string }[];
  };
  device: {
    hotkey: string;
    hotkeyMode: HotkeyMode;
    inputDevice: string | null;
    insertMode: InsertMode;
    repasteHotkey: string | null;
    escCancels: boolean;
    autoStopSecs: number;
    sounds: boolean;
    pillPosition: PillPosition;
    theme: Theme;
    saveHistory: boolean;
    keepDays: number;
  };
}

export interface Entry {
  id: number;
  at: number;
  text: string;
  audioMs: number;
  totalMs: number;
  starred: boolean;
  /** Kikapcsolt mentésnél készült, a kilépéskor elvész. */
  temporary: boolean;
}

/** Egy óra összesítése; `hour` az 1970 óta eltelt órák száma. */
export interface Hour {
  hour: number;
  words: number;
  audioMs: number;
  count: number;
}

export type DictationEvent =
  | { type: "phase"; phase: Phase; message: string | null }
  | { type: "level"; value: number }
  | { type: "result" };

export interface Snapshot {
  settings: Settings;
  /** A legújabb van elöl. */
  history: Entry[];
  stats: Hour[];
  startupError: string | null;
  speechReady: boolean;
  /** Működik, de van pontosabb felismerő. */
  speechOutdated: boolean;
  /** Letöltött bájtok, ha éppen fut a letöltés. */
  installing: number | null;
  downloadSize: number;
  autostart: boolean;
  version: string;
}

export const getSnapshot = () => invoke<Snapshot>("snapshot");
export const listDevices = () => invoke<{ id: string; name: string }[]>("list_devices");
export const saveSettings = (settings: Settings) => invoke<void>("save_settings", { settings });
export const installSpeech = () => invoke<void>("install_speech");
export const toggleDictation = () => invoke<void>("toggle_dictation");
export const cancelDictation = () => invoke<void>("cancel_dictation");
export const copyText = (text: string) => invoke<void>("copy_text", { text });
export const learn = (before: string, after: string) =>
  invoke<Settings["profile"]["dictionary"]>("learn", { before, after });
export const updateHistory = ({ id, text, starred }: Entry) =>
  invoke<void>("update_history", { id, text, starred });
export const deleteHistory = (ids: number[]) => invoke<void>("delete_history", { ids });
export const clearHistory = () => invoke<void>("clear_history");
export const clearStats = () => invoke<void>("clear_stats");
export const exportHistory = (format: string, content: string) =>
  invoke<string>("export_history", { format, content });
export const setAutostart = (on: boolean) => invoke<void>("set_autostart", { on });
export const micTest = (on: boolean) => invoke<void>("mic_test", { on });

const on = <T,>(name: string) => (cb: (payload: T) => void) => listen<T>(name, (e) => cb(e.payload));
export const onInstall = on<number>("install");
export const onDictation = on<DictationEvent>("dictation");
export const onHistory = on<Entry>("history");
export const onNotice = on<string>("notice");
export const onMicLevel = on<number>("mic-level");
export const onMicTestEnd = on<string | null>("mic-test-end");
/** Hangjelzés a pillnek; csak bekapcsolt beállításnál érkezik. */
export const onCue = on<Phase>("cue");
