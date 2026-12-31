import { useEffect, useRef, useState } from "react";
import { cancelDictation, onDictation, toggleDictation, type Entry, type FormatMode, type Hour, type Phase, type Settings } from "./api";
import type { EntryActions, Speech } from "./App";
import { EntryCard } from "./EntryCard";
import { dayStart, minutes, number } from "./text";
import { Empty, Icon, Keys, Segments } from "./ui";
import { createWave } from "./wave";

const MODES: Record<FormatMode, string> = { document: "Levél", chat: "Csevegés", code: "Kód" };
const MODE_HINTS: Record<FormatMode, string> = {
  document: "Nagybetűs mondatkezdés, pont a végén.",
  chat: "Nagybetűs mondatkezdés, záró pont nélkül.",
  code: "Nem javítja a mondatkezdést és a pontot.",
};

export function DictateView(props: {
  settings: Settings;
  update: (next: Settings) => void;
  speech: Speech;
  install: () => void;
  phase: Phase;
  history: Entry[];
  stats: Hour[];
  actions: EntryActions;
  openHistory: () => void;
}) {
  const { settings, update, speech, phase, history, stats, actions } = props;
  const { profile } = settings;
  const midnight = dayStart(Date.now());
  const today = stats.filter((h) => dayStart(h.hour * 3_600_000) === midnight);
  const sum = (key: "words" | "audioMs") => today.reduce((n, h) => n + h[key], 0);
  return (
    <div className="page">
      {speech.ready ? <Stage phase={phase} settings={settings} /> : <Setup speech={speech} onInstall={props.install} />}
      {speech.ready && speech.outdated && (
        <section className="quick">
          <div>
            <h2>Pontosabb felismerő érhető el</h2>
            <p>Kevesebb félrehallott szó, ugyanúgy a gépeden. A letöltés alatt is diktálhatsz.</p>
          </div>
          {speech.installing === null ? (
            <button type="button" className="primary" onClick={props.install}>
              Letöltés ({mb(speech.size)} MB)
            </button>
          ) : (
            <Download speech={speech} />
          )}
        </section>
      )}

      <section className="quick">
        <div>
          <h2>Stílus</h2>
          <p>{profile.format.enabled ? MODE_HINTS[profile.format.mode] : "A formázás ki van kapcsolva."}</p>
        </div>
        {profile.format.enabled ? (
          <Segments
            label="Stílus"
            value={profile.format.mode}
            options={MODES}
            onChange={(mode) => update({ ...settings, profile: { ...profile, format: { ...profile.format, mode } } })}
          />
        ) : (
          <button
            type="button"
            onClick={() => update({ ...settings, profile: { ...profile, format: { ...profile.format, enabled: true } } })}
          >
            Bekapcsolás
          </button>
        )}
      </section>

      <section>
        <div className="section-head">
          <h2>Legutóbbi szövegek</h2>
          {today.length > 0 && <small>Ma {number(sum("words"))} szó, {minutes(sum("audioMs"))} beszéd</small>}
        </div>
        {history.length === 0 ? (
          <Empty title="Még nincs mit mutatni">
            Kattints egy szövegmezőbe bármelyik programban, tartsd lenyomva a gyorsbillentyűt, és beszélj.
          </Empty>
        ) : (
          <>
            <ol className="entries">
              {history.slice(0, 4).map((entry) => <EntryCard key={entry.id} entry={entry} actions={actions} />)}
            </ol>
            {history.length > 4 && (
              <button type="button" className="more" onClick={props.openHistory}>
                Mind a {number(history.length)} szöveg
              </button>
            )}
          </>
        )}
      </section>
    </div>
  );
}

const mb = (bytes: number) => Math.round(bytes / 1e6);

function Download({ speech }: { speech: Speech }) {
  const done = speech.installing ?? 0;
  return (
    <div className="download">
      <progress max={speech.size} value={done} aria-label="Letöltés" />
      <p>
        <b>{Math.floor((done / speech.size) * 100)}%</b> {mb(done)} / {mb(speech.size)} MB
      </p>
    </div>
  );
}

function Setup({ speech, onInstall }: { speech: Speech; onInstall: () => void }) {
  return (
    <section className="stage setup">
      <h1>Egy letöltés, és kezdheted</h1>
      <p>
        A beszédfelismerő a gépeden fut, a hangod nem megy sehova. Magyarul és további 24 európai
        nyelven ért, és magától felismeri, melyiken beszélsz.
      </p>
      {speech.installing === null ? (
        <button type="button" className="on-coral" onClick={onInstall}>
          <Icon name="download" /> Letöltés ({mb(speech.size)} MB)
        </button>
      ) : (
        <Download speech={speech} />
      )}
    </section>
  );
}

const TITLES: Partial<Record<Phase, string>> = {
  recording: "Hallgatlak",
  transcribing: "Leírom, amit mondtál",
  formatting: "Leírom, amit mondtál",
};

function Stage({ phase, settings }: { phase: Phase; settings: Settings }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const wave = useRef<ReturnType<typeof createWave>>(null);
  const recording = phase === "recording";
  const busy = phase === "transcribing" || phase === "formatting";
  const { hotkey, hotkeyMode } = settings.device;

  useEffect(() => {
    const pen = createWave(canvas.current!);
    wave.current = pen;
    const unlisten = onDictation((e) => e.type === "level" && pen.setLevel(e.value));
    return () => {
      pen.stop();
      void unlisten.then((stop) => stop());
    };
  }, []);
  useEffect(() => wave.current?.setActive(recording), [recording]);

  return (
    <section className="stage" data-phase={phase}>
      <div className="stage-top">
        <h1 role="status">{TITLES[phase] ?? "Mondd, és leírom"}</h1>
        {recording && <Timer />}
      </div>
      <canvas ref={canvas} aria-hidden="true" />
      <div className="stage-foot">
        <p>
          <Keys hotkey={hotkey} />
          {hotkeyMode === "pushToTalk"
            ? "Tartsd nyomva, amíg beszélsz. Oda írok, ahol a kurzor áll."
            : "Nyomd meg, beszélj, majd nyomd meg újra. Oda írok, ahol a kurzor áll."}
        </p>
        <div className="actions">
          {recording && <button type="button" onClick={() => void cancelDictation()}>Eldobás</button>}
          <button type="button" className="on-coral" disabled={busy} onClick={() => void toggleDictation()}>
            <Icon name={recording ? "check" : "mic"} />
            {recording ? "Kész, írd le" : busy ? "Egy pillanat" : "Próbafelvétel"}
          </button>
        </div>
      </div>
    </section>
  );
}

function Timer() {
  const [start] = useState(Date.now);
  const [now, setNow] = useState(start);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(timer);
  }, []);
  const total = Math.floor((now - start) / 1000);
  return (
    <span className="timer" aria-hidden="true">
      {Math.floor(total / 60)}:{String(total % 60).padStart(2, "0")}
    </span>
  );
}
