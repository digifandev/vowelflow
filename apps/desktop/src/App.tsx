import { useEffect, useRef, useState } from "react";
import {
  copyText,
  deleteHistory,
  getSnapshot,
  installSpeech,
  learn,
  onDictation,
  onHistory,
  onInstall,
  onNotice,
  saveSettings,
  updateHistory,
  type Entry,
  type Hour,
  type Phase,
  type Settings,
} from "./api";
import { DictateView } from "./DictateView";
import { HistoryView } from "./HistoryView";
import { SettingsView } from "./SettingsView";
import { StatsView } from "./StatsView";
import { Icon, IconButton, Keys, Mark, type IconName } from "./ui";
import { WordsView } from "./WordsView";
import { wordCount } from "./text";

const VIEWS = {
  dictate: ["Diktálás", "mic"],
  history: ["Előzmények", "history"],
  words: ["Szótár", "words"],
  stats: ["Statisztika", "stats"],
  settings: ["Beállítások", "settings"],
} satisfies Record<string, [string, IconName]>;
export type View = keyof typeof VIEWS;
const ORDER = Object.keys(VIEWS) as View[];

export type Speech = { ready: boolean; outdated: boolean; installing: number | null; size: number };

/** Amit egy szöveggel tenni lehet; a Diktálás és az Előzmények oldal közösen használja. */
export interface EntryActions {
  copy: (entry: Entry) => void;
  star: (entry: Entry) => void;
  remove: (entry: Entry) => void;
  /** Visszaadja, mit tanult a javításból. */
  fix: (entry: Entry, text: string) => Promise<string>;
}

export function App() {
  const [view, setView] = useState<View>("dictate");
  const [settings, setSettings] = useState<Settings | null>(null);
  const [speech, setSpeech] = useState<Speech>({ ready: true, outdated: false, installing: null, size: 1 });
  const [history, setHistory] = useState<Entry[]>([]);
  const [stats, setStats] = useState<Hour[]>([]);
  const [about, setAbout] = useState({ autostart: false, version: "" });
  const [phase, setPhase] = useState<Phase>("idle");
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<{ text: string } | null>(null);
  // A mentések sorban futnak, hogy a legutolsó állapot kerüljön a lemezre.
  const queue = useRef<Promise<void>>(Promise.resolve());
  const saved = useRef<Settings | null>(null);

  useEffect(() => {
    getSnapshot().then((s) => {
      saved.current = s.settings;
      setSettings(s.settings);
      setHistory(s.history);
      setStats(s.stats);
      setAbout({ autostart: s.autostart, version: s.version });
      setError(s.startupError);
      setSpeech({ ready: s.speechReady, outdated: s.speechOutdated, installing: s.installing, size: s.downloadSize });
    }, (e) => setError(String(e)));
    const stops = [
      onDictation((e) => {
        if (e.type !== "phase") return;
        setPhase(e.phase);
        if (e.phase === "error") setError(e.message);
        if (e.phase === "recording") setError(null);
      }),
      onHistory((entry) => {
        setHistory((h) => (h.some((e) => e.id === entry.id) ? h : [entry, ...h]));
        const { at, audioMs, text } = entry;
        setStats((s) => [...s, { hour: Math.floor(at / 3_600_000), words: wordCount(text), audioMs, count: 1 }]);
      }),
      onNotice(setError),
      onInstall((done) =>
        setSpeech((s) => (done >= s.size ? { ...s, ready: true, outdated: false, installing: null } : { ...s, installing: done })),
      ),
    ];
    return () => stops.forEach((s) => void s.then((stop) => stop()));
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || e.shiftKey) return;
      const target = e.key === "f" ? "history" : ORDER[Number(e.key) - 1];
      if (!target) return;
      e.preventDefault();
      setView(target);
      if (e.key === "f") requestAnimationFrame(() => document.getElementById("search")?.focus());
    };
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => setToast(null), 2600);
    return () => clearTimeout(timer);
  }, [toast]);

  const theme = settings?.device.theme;
  useEffect(() => {
    if (theme) document.documentElement.dataset.theme = theme;
  }, [theme]);

  if (!settings) return error && <p className="alert" role="alert">{error}</p>;

  const update = (next: Settings) => {
    setSettings(next);
    queue.current = queue.current.then(async () => {
      try {
        await saveSettings(next);
        saved.current = next;
        setError(null);
      } catch (e) {
        setError(String(e));
        setSettings((current) => (current === next ? saved.current : current));
      }
    });
  };

  const fail = (e: unknown) => setError(String(e));
  const say = (text: string) => setToast({ text });
  const replace = (next: Entry) => {
    setHistory((h) => h.map((e) => (e.id === next.id ? next : e)));
    return updateHistory(next);
  };
  const actions: EntryActions = {
    copy: (entry) => void copyText(entry.text).then(() => say("A vágólapra másoltam"), fail),
    star: (entry) => void replace({ ...entry, starred: !entry.starred }).catch(fail),
    remove: (entry) =>
      void deleteHistory([entry.id]).then(() => {
        setHistory((h) => h.filter((e) => e.id !== entry.id));
        say("Töröltem");
      }, fail),
    fix: async (entry, text) => {
      const words = await learn(entry.text, text);
      await replace({ ...entry, text });
      if (words.length > 0) {
        const { profile } = settings;
        const kept = profile.dictionary.filter((e) => !words.some((w) => w.from === e.from.toLowerCase()));
        update({ ...settings, profile: { ...profile, dictionary: [...kept, ...words] } });
      }
      return words.map((w) => `„${w.from}” helyett „${w.to}”`).join(", ");
    },
  };

  const install = () => {
    setError(null);
    setSpeech((s) => ({ ...s, installing: 0 }));
    installSpeech().catch((e) => {
      fail(e);
      setSpeech((s) => ({ ...s, installing: null }));
    });
  };

  return (
    <div className="shell">
      <aside>
        <p className="brand">
          <Mark />
          <span>Vowelflow</span>
        </p>
        <nav aria-label="Nézet">
          {ORDER.map((key) => (
            <button
              key={key}
              title={VIEWS[key][0]}
              aria-current={view === key ? "page" : undefined}
              onClick={() => setView(key)}
            >
              <Icon name={VIEWS[key][1]} />
              <span>{VIEWS[key][0]}</span>
            </button>
          ))}
        </nav>
        <div className="aside-foot">
          <small>Diktálás bárhol</small>
          <Keys hotkey={settings.device.hotkey} />
        </div>
      </aside>
      <main key={view}>
        {error && (
          <div className="alert" role="alert">
            <Icon name="alert" />
            <p>{error}</p>
            <IconButton icon="close" label="Bezárás" onClick={() => setError(null)} />
          </div>
        )}
        {view === "dictate" && (
          <DictateView
            {...{ settings, update, speech, install, phase, history, stats, actions }}
            openHistory={() => setView("history")}
          />
        )}
        {view === "history" && (
          <HistoryView
            {...{ settings, history, actions, say, fail }}
            cleared={() => setHistory([])}
            openSettings={() => setView("settings")}
          />
        )}
        {view === "words" && <WordsView settings={settings} update={update} />}
        {view === "stats" && <StatsView stats={stats} cleared={() => setStats([])} fail={fail} />}
        {view === "settings" && (
          <SettingsView
            {...{ settings, update, fail }}
            about={about}
            onAutostart={(autostart) => setAbout((a) => ({ ...a, autostart }))}
          />
        )}
      </main>
      <div className="toast" role="status" data-open={toast ? "" : undefined}>
        {toast && <><Icon name="check" />{toast.text}</>}
      </div>
    </div>
  );
}
