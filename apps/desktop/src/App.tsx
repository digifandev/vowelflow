import { useEffect, useRef, useState } from "react";
import {
  copyText,
  getSnapshot,
  installSpeech,
  learn,
  onDictation,
  onInstall,
  saveSettings,
  toggleDictation,
  type Dictation,
  type Phase,
  type Settings,
} from "./api";
import { createInk } from "./ink";
import { SettingsView } from "./SettingsView";

/** Azonosítóval, hogy új diktálás érkezésekor se keveredjen, melyiket javítják. */
type Item = Dictation & { id: number };
let lastId = 0;
const numbered = (d: Dictation): Item => ({ ...d, id: ++lastId });

type Speech = { ready: boolean; installing: number | null; size: number };

export function App() {
  const [view, setView] = useState<"dictate" | "settings">("dictate");
  const [settings, setSettings] = useState<Settings | null>(null);
  const [speech, setSpeech] = useState<Speech>({ ready: true, installing: null, size: 1 });
  const [recent, setRecent] = useState<Item[]>([]);
  const [phase, setPhase] = useState<Phase>("idle");
  const [error, setError] = useState<string | null>(null);
  // A mentések sorban futnak, hogy a legutolsó állapot kerüljön a lemezre.
  const queue = useRef<Promise<void>>(Promise.resolve());
  const saved = useRef<Settings | null>(null);

  useEffect(() => {
    getSnapshot().then((s) => {
      saved.current = s.settings;
      setSettings(s.settings);
      setRecent(s.recent.map(numbered));
      setError(s.startupError);
      setSpeech({ ready: s.speechReady, installing: s.installing, size: s.downloadSize });
    }, (e) => setError(String(e)));
    const stops = [
      onDictation((e) => {
        if (e.type === "result") setRecent((r) => [numbered(e.dictation), ...r].slice(0, 20));
        if (e.type === "phase") {
          setPhase(e.phase);
          if (e.phase === "error") setError(e.message);
          if (e.phase === "recording") setError(null);
        }
      }),
      onInstall((done) =>
        setSpeech((s) => (done >= s.size ? { ...s, ready: true, installing: null } : { ...s, installing: done })),
      ),
    ];
    return () => stops.forEach((s) => void s.then((stop) => stop()));
  }, []);

  if (!settings) return error && <p className="error" role="alert">{error}</p>;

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

  /** Átírja a szöveget, és a szótárba teszi, ami tanulható belőle. */
  const fix = async (item: Item, text: string) => {
    const words = await learn(item.text, text);
    setRecent((r) => r.map((d) => (d === item ? { ...d, text } : d)));
    if (words.length > 0) {
      const { profile } = settings;
      const kept = profile.dictionary.filter((e) => !words.some((w) => w.from === e.from.toLowerCase()));
      update({ ...settings, profile: { ...profile, dictionary: [...kept, ...words] } });
    }
    return words.map((w) => `„${w.from}” helyett „${w.to}”`).join(", ");
  };

  const install = () => {
    setError(null);
    setSpeech((s) => ({ ...s, installing: 0 }));
    installSpeech().catch((e) => {
      setError(String(e));
      setSpeech((s) => ({ ...s, installing: null }));
    });
  };

  return (
    <>
      <nav aria-label="Nézet">
        <button aria-current={view === "dictate" || undefined} onClick={() => setView("dictate")}>
          Diktálás
        </button>
        <button aria-current={view === "settings" || undefined} onClick={() => setView("settings")}>
          Beállítások
        </button>
      </nav>
      <main>
        {error && <p className="error" role="alert">{error}</p>}
        {view === "settings" ? (
          <SettingsView settings={settings} update={update} onError={setError} />
        ) : (
          <>
            {speech.ready ? <Stage phase={phase} settings={settings} /> : <Setup speech={speech} onInstall={install} />}
            <Recent items={recent} onFix={fix} onError={setError} />
          </>
        )}
      </main>
    </>
  );
}

function Setup({ speech, onInstall }: { speech: Speech; onInstall: () => void }) {
  const mb = (bytes: number) => Math.round(bytes / 1e6);
  return (
    <section className="stage setup">
      <h1>Egy letöltés, és kezdheted</h1>
      <p>
        A beszédfelismerő a gépeden fut, a hangod nem megy sehova. Magyarul és további 24 európai
        nyelven ért, és magától felismeri, melyiken beszélsz.
      </p>
      {speech.installing === null ? (
        <button className="primary" onClick={onInstall}>
          Letöltés ({mb(speech.size)} MB)
        </button>
      ) : (
        <>
          <progress max={speech.size} value={speech.installing} aria-label="Letöltés" />
          <p role="status">
            {mb(speech.installing)} / {mb(speech.size)} MB
          </p>
        </>
      )}
    </section>
  );
}

const TITLES: Partial<Record<Phase, string>> = {
  recording: "Hallgatlak",
  transcribing: "Leírom, amit mondtál…",
  formatting: "Leírom, amit mondtál…",
};

function Stage({ phase, settings }: { phase: Phase; settings: Settings }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const ink = useRef<ReturnType<typeof createInk>>(null);
  const recording = phase === "recording";
  const { hotkey, hotkeyMode } = settings.device;

  useEffect(() => {
    const pen = createInk(canvas.current!);
    ink.current = pen;
    const unlisten = onDictation((e) => e.type === "level" && pen.setLevel(e.value));
    return () => {
      pen.stop();
      void unlisten.then((stop) => stop());
    };
  }, []);
  useEffect(() => ink.current?.setActive(recording), [recording]);

  return (
    <section className="stage" data-recording={recording || undefined}>
      <h1 role="status">{TITLES[phase] ?? "Mondd, és leírom"}</h1>
      <canvas ref={canvas} aria-hidden="true" />
      <p className="hint">
        <Keys hotkey={hotkey} />
        <span>
          {hotkeyMode === "pushToTalk"
            ? "Tartsd nyomva, amíg beszélsz. Oda ír, ahol a kurzor áll."
            : "Nyomd meg, beszélj, majd nyomd meg újra. Oda ír, ahol a kurzor áll."}
        </span>
      </p>
      <button
        className={recording ? "primary" : undefined}
        disabled={phase === "transcribing" || phase === "formatting"}
        onClick={() => void toggleDictation()}
      >
        {recording ? "Leállítás" : "Felvétel itt"}
      </button>
    </section>
  );
}

export function Keys({ hotkey }: { hotkey: string }) {
  return (
    <span className="keys">
      {hotkey.split("+").map((key) => (
        <kbd key={key}>{key === "Space" ? "Szóköz" : key}</kbd>
      ))}
    </span>
  );
}

function Recent(props: {
  items: Item[];
  onFix: (item: Item, text: string) => Promise<string>;
  onError: (e: string) => void;
}) {
  const { items, onFix, onError } = props;
  const [copied, setCopied] = useState<number | null>(null);
  const [editing, setEditing] = useState<{ id: number; text: string } | null>(null);
  const [learned, setLearned] = useState<{ id: number; words: string } | null>(null);
  const copy = (id: number, text: string) =>
    copyText(text).then(() => {
      setCopied(id);
      setTimeout(() => setCopied((c) => (c === id ? null : c)), 1500);
    }, (e) => onError(String(e)));
  const save = (item: Item, id: number, text: string) =>
    onFix(item, text.trim()).then((words) => {
      setLearned({ id, words });
      setEditing(null);
    }, (e) => onError(String(e)));
  return (
    <section className="recent">
      <h2>Legutóbbi szövegek</h2>
      {items.length === 0 && <p>Itt jelennek meg a diktálásaid, amíg a program fut.</p>}
      <ol>
        {items.map((d) => {
          const id = d.id;
          return editing?.id === id ? (
            <li key={id}>
              <textarea
                aria-label="Szöveg javítása"
                autoFocus
                rows={3}
                value={editing.text}
                onChange={(e) => setEditing({ id, text: e.target.value })}
                onKeyDown={(e) => e.key === "Escape" && setEditing(null)}
              />
              <small>Írd át, amit félrehallottam, és megjegyzem.</small>
              <div className="actions">
                <button onClick={() => setEditing(null)}>Mégse</button>
                <button disabled={!editing.text.trim()} onClick={() => void save(d, id, editing.text)}>
                  Mentés
                </button>
              </div>
            </li>
          ) : (
            <li key={id}>
              <p>{d.text}</p>
              <small role={learned?.id === id ? "status" : undefined}>
                {learned?.id !== id
                  ? `${seconds(d.audioMs)} mp beszéd, ${seconds(d.totalMs)} mp alatt leírva`
                  : learned.words
                    ? `Megtanultam: ${learned.words}`
                    : "Javítva. Gyakori szót nem tanulok meg, mert máshol hibát okozna."}
              </small>
              <div className="actions">
                <button onClick={() => setEditing({ id, text: d.text })}>Javítás</button>
                <button onClick={() => void copy(id, d.text)}>{copied === id ? "Másolva" : "Másolás"}</button>
              </div>
            </li>
          );
        })}
      </ol>
    </section>
  );
}

const seconds = (ms: number) => (ms / 1000).toFixed(1).replace(".", ",");
