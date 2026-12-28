import { useEffect, useState, type KeyboardEvent, type ReactNode } from "react";
import { Keys } from "./App";
import { listDevices, type FormatMode, type HotkeyMode, type InsertMode, type Settings } from "./api";

type Entry = Settings["profile"]["dictionary"][number];

export function SettingsView(props: {
  settings: Settings;
  update: (next: Settings) => void;
  onError: (e: string) => void;
}) {
  const { settings, update, onError } = props;
  const { device, profile } = settings;
  const [devices, setDevices] = useState<{ id: string; name: string }[]>([]);
  useEffect(() => {
    listDevices().then(setDevices, (e) => onError(String(e)));
  }, []);

  const setDevice = (patch: Partial<Settings["device"]>) =>
    update({ ...settings, device: { ...device, ...patch } });
  const setFormat = (patch: Partial<Settings["profile"]["format"]>) =>
    update({ ...settings, profile: { ...profile, format: { ...profile.format, ...patch } } });

  return (
    <>
      <section>
        <h2>Diktálás</h2>
        <Field label="Gyorsbillentyű">
          <HotkeyField value={device.hotkey} onChange={(hotkey) => setDevice({ hotkey })} />
        </Field>
        <Choice<HotkeyMode>
          label="Felvétel"
          value={device.hotkeyMode}
          onChange={(hotkeyMode) => setDevice({ hotkeyMode })}
          options={{ pushToTalk: "Nyomva tartva", toggle: "Ki-be kapcsolva" }}
        />
        <Field label="Mikrofon">
          <select
            aria-label="Mikrofon"
            value={device.inputDevice ?? ""}
            onChange={(e) => setDevice({ inputDevice: e.target.value || null })}
          >
            <option value="">A rendszer alapértelmezettje</option>
            {device.inputDevice && !devices.some((d) => d.id === device.inputDevice) && (
              <option value={device.inputDevice}>Nem csatlakozó mikrofon</option>
            )}
            {devices.map((d) => (
              <option key={d.id} value={d.id}>{d.name}</option>
            ))}
          </select>
        </Field>
        <Choice<InsertMode>
          label="A szöveg útja"
          value={device.insertMode}
          onChange={(insertMode) => setDevice({ insertMode })}
          options={{ paste: "Beillesztés", type: "Gépelés", clipboard: "Vágólap" }}
        />
      </section>

      <section>
        <h2>Formázás</h2>
        <Switch
          label="Szöveg formázása"
          checked={profile.format.enabled}
          onChange={(enabled) => setFormat({ enabled })}
        />
        {profile.format.enabled && (
          <>
            <Choice<FormatMode>
              label="Stílus"
              value={profile.format.mode}
              onChange={(mode) => setFormat({ mode })}
              options={{ document: "Levél", chat: "Csevegés", code: "Kód" }}
            />
            <Switch
              label="Töltelékszavak törlése (öö, hmm)"
              checked={profile.format.removeFillers}
              onChange={(removeFillers) => setFormat({ removeFillers })}
            />
          </>
        )}
      </section>

      <Dictionary
        entries={profile.dictionary}
        onChange={(dictionary) => update({ ...settings, profile: { ...profile, dictionary } })}
      />
    </>
  );
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="field">
      <span>{label}</span>
      {children}
    </div>
  );
}

function Choice<T extends string>(props: {
  label: string;
  value: T;
  options: Record<T, string>;
  onChange: (value: T) => void;
}) {
  return (
    <Field label={props.label}>
      <div className="choice" role="radiogroup" aria-label={props.label}>
        {(Object.keys(props.options) as T[]).map((key) => (
          <label key={key}>
            <input
              type="radio"
              name={props.label}
              checked={props.value === key}
              onChange={() => props.onChange(key)}
            />
            <span>{props.options[key]}</span>
          </label>
        ))}
      </div>
    </Field>
  );
}

function Switch(props: { label: string; checked: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="field">
      <span>{props.label}</span>
      <input
        type="checkbox"
        role="switch"
        checked={props.checked}
        onChange={(e) => props.onChange(e.target.checked)}
      />
    </label>
  );
}

function HotkeyField({ value, onChange }: { value: string; onChange: (hotkey: string) => void }) {
  const [capturing, setCapturing] = useState(false);
  const onKeyDown = (e: KeyboardEvent) => {
    if (!capturing) return;
    e.preventDefault();
    if (e.code === "Escape") return setCapturing(false);
    if (/^(Control|Shift|Alt|Meta|OS)/.test(e.code)) return;
    const mods = [
      e.ctrlKey && "Ctrl",
      e.altKey && "Alt",
      e.shiftKey && "Shift",
      e.metaKey && "Super",
    ].filter(Boolean);
    // Módosító nélkül csak funkcióbillentyű jó, különben a gépelést venné el.
    const hasRealModifier = e.ctrlKey || e.altKey || e.metaKey;
    if (!hasRealModifier && !/^F\d+$/.test(e.code)) return;
    setCapturing(false);
    onChange([...mods, e.code.replace(/^(Key|Digit)/, "")].join("+"));
  };
  return (
    <button
      type="button"
      className="hotkey"
      aria-label={`Gyorsbillentyű: ${value}. Módosítás`}
      onClick={() => setCapturing(true)}
      onBlur={() => setCapturing(false)}
      onKeyDown={onKeyDown}
    >
      {capturing ? "Nyomd le az új kombinációt" : <><Keys hotkey={value} /> Módosítás</>}
    </button>
  );
}

function Dictionary({ entries, onChange }: { entries: Entry[]; onChange: (entries: Entry[]) => void }) {
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  return (
    <section>
      <h2>Szótár</h2>
      <p>Ha egy nevet vagy szakszót rendre félrehall, itt megadhatod a helyes alakját.</p>
      {entries.map((entry, i) => (
        <div className="entry" key={`${i}-${entry.from}`}>
          <span>{entry.from}</span>
          <span>{entry.to}</span>
          <button
            type="button"
            aria-label={`${entry.from} törlése`}
            onClick={() => onChange(entries.filter((_, j) => j !== i))}
          >
            Törlés
          </button>
        </div>
      ))}
      <form
        className="entry"
        onSubmit={(e) => {
          e.preventDefault();
          onChange([...entries, { from: from.trim(), to: to.trim() }]);
          setFrom("");
          setTo("");
        }}
      >
        <input value={from} onChange={(e) => setFrom(e.target.value)} placeholder="Ezt hallja" aria-label="Ezt hallja" />
        <input value={to} onChange={(e) => setTo(e.target.value)} placeholder="Ezt írja" aria-label="Ezt írja" />
        <button disabled={!from.trim() || !to.trim()}>Hozzáadás</button>
      </form>
    </section>
  );
}
