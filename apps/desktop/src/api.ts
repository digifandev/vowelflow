import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

// A crates/hangtoll-core/src/{settings,pipeline}.rs típusainak tükre.
export type FormatMode = "document" | "chat" | "code";
export type HotkeyMode = "pushToTalk" | "toggle";
export type InsertMode = "paste" | "type" | "clipboard";
export type Phase = "idle" | "recording" | "transcribing" | "formatting" | "done" | "error";

export interface Settings {
  version: number;
  profile: {
    language: string | null;
    format: { enabled: boolean; mode: FormatMode; removeFillers: boolean };
    dictionary: { from: string; to: string }[];
  };
  device: {
    hotkey: string;
    hotkeyMode: HotkeyMode;
    inputDevice: string | null;
    insertMode: InsertMode;
  };
}

export interface Dictation {
  raw: string;
  text: string;
  audioMs: number;
  sttMs: number;
  formatMs: number;
  totalMs: number;
}

export type DictationEvent =
  | { type: "phase"; phase: Phase; message: string | null }
  | { type: "level"; value: number }
  | { type: "result"; dictation: Dictation };

export interface Snapshot {
  settings: Settings;
  recent: Dictation[];
  startupError: string | null;
  speechReady: boolean;
  /** Letöltött bájtok, ha éppen fut a letöltés. */
  installing: number | null;
  downloadSize: number;
}

export const getSnapshot = () => invoke<Snapshot>("snapshot");
export const listDevices = () => invoke<{ id: string; name: string }[]>("list_devices");
export const saveSettings = (settings: Settings) => invoke<void>("save_settings", { settings });
export const installSpeech = () => invoke<void>("install_speech");
export const toggleDictation = () => invoke<void>("toggle_dictation");
export const copyText = (text: string) => invoke<void>("copy_text", { text });
export const learn = (before: string, after: string) =>
  invoke<Settings["profile"]["dictionary"]>("learn", { before, after });
export const onInstall = (cb: (done: number) => void) => listen<number>("install", (e) => cb(e.payload));
export const onDictation = (cb: (e: DictationEvent) => void) =>
  listen<DictationEvent>("dictation", (e) => cb(e.payload));
