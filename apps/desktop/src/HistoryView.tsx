import { useMemo, useState } from "react";
import { clearHistory, exportHistory, type Entry, type Settings } from "./api";
import type { EntryActions } from "./App";
import { EntryCard } from "./EntryCard";
import { dayName, dayStart, exportText, fold, number, type ExportFormat } from "./text";
import { ConfirmButton, Empty, Icon, IconButton, Page } from "./ui";

const PAGE = 60;

export function HistoryView(props: {
  settings: Settings;
  history: Entry[];
  actions: EntryActions;
  say: (text: string) => void;
  fail: (e: unknown) => void;
  cleared: () => void;
  openSettings: () => void;
}) {
  const { settings, history, actions, say, fail } = props;
  const [query, setQuery] = useState("");
  const [starred, setStarred] = useState(false);
  const [limit, setLimit] = useState(PAGE);

  const needle = fold(query.trim());
  const folded = useMemo(() => history.map((e) => fold(e.text)), [history]);
  const found = useMemo(
    () => history.filter((e, i) => (!starred || e.starred) && folded[i].includes(needle)),
    [history, folded, needle, starred],
  );
  const days: { day: number; entries: Entry[] }[] = [];
  for (const entry of found.slice(0, limit)) {
    const day = dayStart(entry.at);
    if (days.at(-1)?.day === day) days.at(-1)!.entries.push(entry);
    else days.push({ day, entries: [entry] });
  }

  const save = (format: ExportFormat) =>
    exportHistory(format, exportText(found, format)).then((path) => say(`Elmentve: ${path}`), fail);
  const { saveHistory, keepDays } = settings.device;

  return (
    <Page
      title="Előzmények"
      intro={
        <>
          {!saveHistory
            ? "Az új szövegek csak a program bezárásáig maradnak meg."
            : keepDays > 0
              ? `A szövegek ${keepDays} napig maradnak meg, a megjelöltek tovább, és csak ezen a gépen.`
              : "A szövegek csak ezen a gépen vannak meg, amíg nem törlöd őket."}{" "}
          <button type="button" className="link" onClick={props.openSettings}>Módosítás</button>
        </>
      }
    >
      {history.length === 0 ? (
        <Empty title="Itt lesz minden, amit diktálsz">
          Később visszakeresheted, kijavíthatod vagy újra kimásolhatod a szövegeidet.
        </Empty>
      ) : (
        <>
          <div className="toolbar">
            <label className="search">
              <Icon name="search" />
              <input
                id="search"
                type="search"
                placeholder="Keresés a szövegekben"
                aria-label="Keresés a szövegekben"
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setLimit(PAGE);
                }}
              />
              {!query && <kbd>Ctrl F</kbd>}
            </label>
            <IconButton icon="star" label="Csak a megjelöltek" pressed={starred} onClick={() => setStarred(!starred)} />
          </div>
          <p className="count" role="status">
            {needle || starred ? `${number(found.length)} találat` : `${number(history.length)} szöveg`}
          </p>
          {found.length === 0 && (
            <Empty
              title={needle ? "Erre nincs találat" : "Még semmit sem jelöltél meg"}
              action={
                <button
                  type="button"
                  onClick={() => {
                    setQuery("");
                    setStarred(false);
                  }}
                >
                  Minden szöveg
                </button>
              }
            >
              {needle ? "Próbáld rövidebb szóval. Az ékezetek nem számítanak." : "A csillaggal megjelölt szövegek itt gyűlnek."}
            </Empty>
          )}
          {days.map(({ day, entries }) => (
            <section key={day}>
              <h2 className="day">{dayName(day)}</h2>
              <ol className="entries">
                {entries.map((entry) => (
                  <EntryCard key={entry.id} entry={entry} actions={actions}>
                    {needle ? <Marked text={entry.text} needle={needle} /> : undefined}
                  </EntryCard>
                ))}
              </ol>
            </section>
          ))}
          {found.length > limit && (
            <button type="button" className="more" onClick={() => setLimit(limit + PAGE)}>Régebbiek</button>
          )}
          {found.length > 0 && (
            <section className="tail">
              <div>
                <h2>Mentés fájlba</h2>
                <p>{needle || starred ? "Csak a mostani találatok" : "Minden szöveg"} a Letöltések mappába.</p>
              </div>
              <div className="actions">
                <button type="button" onClick={() => void save("txt")}>Szöveg</button>
                <button type="button" onClick={() => void save("md")}>Markdown</button>
                <button type="button" onClick={() => void save("csv")}>Excel (CSV)</button>
              </div>
            </section>
          )}
          <section className="tail">
            <div>
              <h2>Előzmények törlése</h2>
              <p>A megjelölt szövegeket is törli, és nem vonható vissza.</p>
            </div>
            <ConfirmButton
              label="Összes törlése"
              confirm={`Törlöd mind a ${number(history.length)} szöveget?`}
              onConfirm={() => void clearHistory().then(props.cleared, fail)}
            />
          </section>
        </>
      )}
    </Page>
  );
}

function Marked({ text, needle }: { text: string; needle: string }) {
  const parts = [];
  const folded = fold(text);
  let from = 0;
  for (let at = folded.indexOf(needle); at >= 0; at = folded.indexOf(needle, from)) {
    parts.push(text.slice(from, at), <mark key={at}>{text.slice(at, at + needle.length)}</mark>);
    from = at + needle.length;
  }
  return <>{parts}{text.slice(from)}</>;
}
