import { useState } from "react";
import type { Settings } from "./api";
import { fold } from "./text";
import { Empty, IconButton, Page, Segments, Switch } from "./ui";

type Tab = "dictionary" | "snippets" | "commands";
const TABS: Record<Tab, string> = { dictionary: "Szavak", snippets: "Sablonok", commands: "Hangparancsok" };

export function WordsView({ settings, update }: { settings: Settings; update: (next: Settings) => void }) {
  const [tab, setTab] = useState<Tab>("dictionary");
  const { profile } = settings;
  const patch = (next: Partial<Settings["profile"]>) => update({ ...settings, profile: { ...profile, ...next } });
  return (
    <Page title="Szótár" intro="Tanítsd meg a saját neveidet, szövegeidet és parancsaidat.">
      <Segments label="Szótár része" value={tab} options={TABS} onChange={setTab} />
      {tab === "dictionary" && (
        <Dictionary entries={profile.dictionary} onChange={(dictionary) => patch({ dictionary })} />
      )}
      {tab === "snippets" && <Snippets snippets={profile.snippets} onChange={(snippets) => patch({ snippets })} />}
      {tab === "commands" && (
        <Commands
          format={profile.format}
          onChange={(voiceCommands) => patch({ format: { ...profile.format, voiceCommands, enabled: voiceCommands || profile.format.enabled } })}
        />
      )}
    </Page>
  );
}

type Word = Settings["profile"]["dictionary"][number];
function Dictionary({ entries, onChange }: { entries: Word[]; onChange: (entries: Word[]) => void }) {
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [query, setQuery] = useState("");
  const needle = fold(query.trim());
  const shown = entries.filter((e) => fold(`${e.from} ${e.to}`).includes(needle));
  return (
    <section>
      <p className="lead">
        Ha egy nevet vagy szakszót rendre félrehallok, itt add meg a helyes alakját. A javításaidból is ide kerülnek szavak.
      </p>
      <form
        className="card word-form"
        onSubmit={(e) => {
          e.preventDefault();
          const same = (w: Word) => w.from.toLowerCase() === from.trim().toLowerCase();
          onChange([...entries.filter((w) => !same(w)), { from: from.trim(), to: to.trim() }]);
          setFrom("");
          setTo("");
        }}
      >
        <label>Ezt hallom<input value={from} onChange={(e) => setFrom(e.target.value)} placeholder="döníz" /></label>
        <label>Ezt írjam<input value={to} onChange={(e) => setTo(e.target.value)} placeholder="Denise" /></label>
        <button className="primary" disabled={!from.trim() || !to.trim()}>Hozzáadás</button>
      </form>
      {entries.length > 8 && (
        <input
          type="search"
          className="filter"
          placeholder="Szűrés"
          aria-label="Szavak szűrése"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      )}
      {entries.length === 0 ? (
        <Empty title="Még üres a szótárad">Vegyél fel egy szót, vagy javíts ki egy diktálást.</Empty>
      ) : (
        <ul className="rows">
          {shown.toReversed().map((entry) => (
            <li key={`${entry.from}→${entry.to}`}>
              <span className="heard">„{entry.from}”</span>
              <b>{entry.to}</b>
              <IconButton icon="trash" label={`${entry.from} törlése`} onClick={() => onChange(entries.filter((e) => e !== entry))} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

type Snippet = Settings["profile"]["snippets"][number];
function Snippets({ snippets, onChange }: { snippets: Snippet[]; onChange: (snippets: Snippet[]) => void }) {
  const [trigger, setTrigger] = useState("");
  const [text, setText] = useState("");
  const [editing, setEditing] = useState<Snippet | null>(null);
  const reset = () => {
    setEditing(null);
    setTrigger("");
    setText("");
  };
  const same = (s: Snippet) => s.trigger.toLowerCase() === trigger.trim().toLowerCase();
  return (
    <section>
      <p className="lead">
        Mondj egy rövid nevet, és a teljes szöveget írom a helyére: aláírást, címet, gyakori választ.
      </p>
      <form
        className="card snippet-form"
        onSubmit={(e) => {
          e.preventDefault();
          onChange([...snippets.filter((s) => s !== editing && !same(s)), { trigger: trigger.trim(), text: text.trim() }]);
          reset();
        }}
      >
        <label>Ha ezt mondom<input value={trigger} onChange={(e) => setTrigger(e.target.value)} placeholder="aláírásom" /></label>
        <label>
          Ezt írjam be
          <textarea rows={3} value={text} onChange={(e) => setText(e.target.value)} placeholder={"Üdvözlettel,\nMinta Márton"} />
        </label>
        <div className="actions">
          {editing && <button type="button" onClick={reset}>Mégse</button>}
          <button className="primary" disabled={!trigger.trim() || !text.trim()}>
            {editing ? "Mentés" : "Hozzáadás"}
          </button>
        </div>
      </form>
      {snippets.length === 0 ? (
        <Empty title="Még nincs sablonod">Olyan nevet válassz, amelyet más mondatban nem szoktál kimondani.</Empty>
      ) : (
        <ul className="rows">
          {snippets.map((s) => (
            <li key={s.trigger}>
              <span className="heard">„{s.trigger}”</span>
              <p>{s.text}</p>
              <span className="actions">
                <IconButton
                  icon="edit"
                  label={`${s.trigger} szerkesztése`}
                  onClick={() => {
                    setEditing(s);
                    setTrigger(s.trigger);
                    setText(s.text);
                  }}
                />
                <IconButton icon="trash" label={`${s.trigger} törlése`} onClick={() => {
                  if (editing === s) reset();
                  onChange(snippets.filter((x) => x !== s));
                }} />
              </span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

// A crates/hangtoll-core/src/format.rs COMMANDS listájának tükre.
const COMMANDS = [
  ["új sor", "új sorban folytatom"],
  ["új bekezdés", "üres sort is hagyok"],
  ["vessző", ","],
  ["kérdőjel", "?"],
  ["felkiáltójel", "!"],
  ["kettőspont", ":"],
  ["pontosvessző", ";"],
  ["gondolatjel", "–"],
];

function Commands(props: { format: Settings["profile"]["format"]; onChange: (on: boolean) => void }) {
  return (
    <section>
      <Switch
        label="Hangparancsok"
        hint="Bekapcsolva ezek a szavak jelként kerülnek a szövegbe, magyar diktálásnál."
        checked={props.format.voiceCommands && props.format.enabled}
        onChange={props.onChange}
      />
      <ul className="rows commands">
        {COMMANDS.map(([say, write]) => (
          <li key={say}><span className="heard">„{say}”</span><b>{write}</b></li>
        ))}
      </ul>
      <p className="lead">
        A „pont” nincs köztük, mert gyakori szó, és a mondat végére enélkül is kiteszem.
      </p>
    </section>
  );
}
