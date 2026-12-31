/**
 * Minta-háttér: a felület sima böngészőben is fut vele (`npm run dev`), példaadatokkal.
 * Csak fejlesztéskor töltődik be, a kész programba nem kerül bele.
 */
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";

const HOUR = 3_600_000;
const now = Date.now();
const query = new URLSearchParams(location.search);

const settings = {
  version: 1,
  profile: {
    language: null,
    format: { enabled: true, mode: "document", removeFillers: true, voiceCommands: true },
    dictionary: [
      { from: "döníz", to: "Denise" },
      { from: "kovács és társa", to: "Kovács & Társa Kft." },
      { from: "nyúszletter", to: "newsletter" },
    ],
    snippets: [
      { trigger: "aláírásom", text: "Üdvözlettel,\nMinta Márton\n+36 30 555 0100" },
      { trigger: "irodai cím", text: "1051 Budapest, Példa utca 12. II. emelet" },
    ],
  },
  device: {
    hotkey: "Ctrl+Shift+Space",
    hotkeyMode: "pushToTalk",
    inputDevice: null,
    insertMode: "paste",
    repasteHotkey: "Ctrl+Alt+V",
    escCancels: true,
    autoStopSecs: 0,
    sounds: false,
    pillPosition: "bottom",
    theme: query.get("theme") ?? "dark",
    saveHistory: true,
    keepDays: 0,
  },
};

const TEXTS: [number, string, boolean?][] = [
  [0.2, "Szia Anna! Átnéztem az ajánlatot, a második oldalon a határidőt még pontosítani kellene. Holnap délelőtt felhívlak."],
  [0.6, "Küldd el a fájlt WhatsAppon, légyszi."],
  [1.4, "Töltsd fel a kódot a GitHubra, és írj egy rövid leírást is mellé.", true],
  [3.1, "Ne felejtsem el: tej, kenyér, kávé, és a csomag a postán."],
  [25, "Kedves Denise! Köszönöm a gyors választ, a szerdai időpont tökéletes. A megbeszélést a Google Meeten tartjuk.", true],
  [27, "Rendeltem egy pizzát és egy Coca-Colát."],
  [29, "A bevezetőt rövidebbre venném, az első bekezdés két mondata ugyanazt mondja."],
  [50, "Nyisd meg a Chrome-ot, és töltsd le a drivert."],
  [75, "Az értekezlet jegyzete: a honlap új képei péntekre készülnek el, a hírlevél jövő kedden megy ki."],
];
const words = (text: string) => text.split(/\s+/).filter(Boolean).length;
const entry = ([hours, text, starred]: (typeof TEXTS)[number], i: number) => ({
  id: TEXTS.length - i,
  at: Math.round(now - hours * HOUR),
  text,
  raw: text.toLowerCase(),
  audioMs: words(text) * 420,
  totalMs: 600 + words(text) * 90,
  starred: !!starred,
});

const empty = query.has("empty");
let history = empty ? [] : TEXTS.map(entry);
let stats = empty
  ? []
  : Array.from({ length: 34 }, (_, day) => {
      const count = [9, 14, 6, 11, 17, 4, 3][day % 7];
      return { hour: Math.floor(now / HOUR) - day * 24, words: count * 23, audioMs: count * 9_400, count };
    }).filter((_, day) => day < 12 || day % 5 !== 0);

const speak = async (text: string) => {
  const phase = (p: string) => emit("dictation", { type: "phase", phase: p, message: null });
  await phase("recording");
  const start = Date.now();
  const timer = setInterval(() => {
    const t = (Date.now() - start) / 1000;
    const value = Math.max(0.004, 0.09 * Math.abs(Math.sin(t * 5.2) * Math.sin(t * 1.7 + 0.6)));
    void emit("dictation", { type: "level", value });
  }, 50);
  return async () => {
    clearInterval(timer);
    await phase("transcribing");
    await new Promise((r) => setTimeout(r, 900));
    const e = { ...entry([0, text], 0), id: Date.now(), at: Date.now() };
    history = [e, ...history];
    await emit("dictation", { type: "result", dictation: { ...e, sttMs: 700, formatMs: 20 } });
    await emit("history", e);
    await phase("done");
    setTimeout(() => void phase("idle"), 900);
  };
};
let stop: null | (() => Promise<void>) = null;
let micTimer = 0;

mockWindows("settings");
mockIPC(
  async (cmd, args) => {
    const a = (args ?? {}) as Record<string, never>;
    switch (cmd) {
      case "snapshot":
        return {
          settings,
          recent: history,
          history,
          stats,
          startupError: query.get("error"),
          speechReady: !query.has("setup"),
          speechOutdated: query.has("outdated"),
          installing: null,
          downloadSize: 424_780_300,
          autostart: false,
          version: "0.2.0",
        };
      case "list_devices":
        return [{ id: "1", name: "Mikrofontömb (Realtek Audio)" }, { id: "2", name: "USB-mikrofon" }];
      case "save_settings":
        if (!a.settings) throw "Nincs mit menteni";
        return;
      case "toggle_dictation":
        if (stop) {
          void stop();
          stop = null;
        } else stop = await speak("Ez egy próbamondat a felület kipróbálásához.");
        return;
      case "cancel_dictation":
        stop = null;
        return emit("dictation", { type: "phase", phase: "idle", message: null });
      case "learn":
        return [{ from: "próbamondat", to: "próbaszöveg" }];
      case "delete_history":
        history = history.filter((e) => !(a.ids as number[]).includes(e.id));
        return;
      case "clear_history":
        history = [];
        return;
      case "clear_stats":
        stats = [];
        return;
      case "export_history":
        return `C:\\Users\\Minta\\Downloads\\vowelflow-elozmenyek.${a.format}`;
      case "install_speech":
        for (let done = 0; done <= 424_780_300; done += 8_495_606) {
          await emit("install", done);
          await new Promise((r) => setTimeout(r, 80));
        }
        return;
      case "mic_test":
        clearInterval(micTimer);
        if (a.on) micTimer = window.setInterval(() => void emit("mic-level", 0.02 + Math.random() * 0.08), 60);
        return;
    }
  },
  { shouldMockEvents: true },
);
