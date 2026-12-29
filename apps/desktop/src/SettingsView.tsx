import { useEffect, useState } from "react";
import {
  listDevices,
  micTest,
  onMicLevel,
  onMicTestEnd,
  setAutostart,
  type HotkeyMode,
  type InsertMode,
  type PillPosition,
  type Settings,
  type Theme,
} from "./api";
import { Field, HotkeyField, IconButton, Page, Segments, Switch } from "./ui";

export function SettingsView(props: {
  settings: Settings;
  update: (next: Settings) => void;
  fail: (e: unknown) => void;
  about: { autostart: boolean; version: string };
  onAutostart: (on: boolean) => void;
}) {
  const { settings, update, fail, about } = props;
  const { device, profile } = settings;
  const [devices, setDevices] = useState<{ id: string; name: string }[]>([]);
  useEffect(() => {
    listDevices().then(setDevices, fail);
  }, []);

  const set = (patch: Partial<Settings["device"]>) => update({ ...settings, device: { ...device, ...patch } });
  const setFormat = (patch: Partial<Settings["profile"]["format"]>) =>
    update({ ...settings, profile: { ...profile, format: { ...profile.format, ...patch } } });

  return (
    <Page title="Beállítások">
      <section>
        <h2>Felvétel</h2>
        <Field label="Gyorsbillentyű">
          <HotkeyField label="Gyorsbillentyű" value={device.hotkey} onChange={(hotkey) => set({ hotkey })} />
        </Field>
        <Field label="Így működjön">
          <Segments<HotkeyMode>
            label="A gyorsbillentyű működése"
            value={device.hotkeyMode}
            onChange={(hotkeyMode) => set({ hotkeyMode })}
            options={{ pushToTalk: "Nyomva tartva", toggle: "Ki-be kapcsolva" }}
          />
        </Field>
        <Field
          label="Leállás csendnél"
          hint={device.hotkeyMode === "toggle" ? "Ha elhallgatsz, magamtól befejezem." : "Nyomva tartott billentyűnél nem lép életbe."}
        >
          <select
            aria-label="Leállás csendnél"
            value={device.autoStopSecs}
            onChange={(e) => set({ autoStopSecs: Number(e.target.value) })}
          >
            <option value={0}>Soha</option>
            <option value={2}>2 másodperc után</option>
            <option value={4}>4 másodperc után</option>
            <option value={8}>8 másodperc után</option>
          </select>
        </Field>
        <Switch
          label="Eldobás Esc-kel"
          hint="Csak felvétel közben figyelem az Esc billentyűt."
          checked={device.escCancels}
          onChange={(escCancels) => set({ escCancels })}
        />
        <Field label="Mikrofon">
          <select
            aria-label="Mikrofon"
            value={device.inputDevice ?? ""}
            onChange={(e) => set({ inputDevice: e.target.value || null })}
          >
            <option value="">A rendszer alapértelmezettje</option>
            {device.inputDevice && !devices.some((d) => d.id === device.inputDevice) && (
              <option value={device.inputDevice}>Nem csatlakozó mikrofon</option>
            )}
            {devices.map((d) => <option key={d.id} value={d.id}>{d.name}</option>)}
          </select>
        </Field>
        <MicTest key={device.inputDevice} fail={fail} />
      </section>

      <section>
        <h2>Szöveg</h2>
        <Field label="Így kerüljön a helyére">
          <Segments<InsertMode>
            label="A szöveg útja"
            value={device.insertMode}
            onChange={(insertMode) => set({ insertMode })}
            options={{ paste: "Beillesztés", type: "Gépelés", clipboard: "Vágólap" }}
          />
        </Field>
        <Field label="Utolsó szöveg újra" hint="Beilleszti még egyszer, ha rossz ablakba került.">
          <span className="actions">
            {device.repasteHotkey && (
              <IconButton icon="close" label="Gyorsbillentyű törlése" onClick={() => set({ repasteHotkey: null })} />
            )}
            <HotkeyField
              label="Utolsó szöveg újra"
              value={device.repasteHotkey}
              onChange={(repasteHotkey) => set({ repasteHotkey })}
            />
          </span>
        </Field>
        <Switch
          label="Szöveg formázása"
          hint="A stílust a Diktálás oldalon választod."
          checked={profile.format.enabled}
          onChange={(enabled) => setFormat({ enabled })}
        />
        {profile.format.enabled && (
          <Switch
            label="Töltelékszavak törlése"
            hint="Például öö, hmm."
            checked={profile.format.removeFillers}
            onChange={(removeFillers) => setFormat({ removeFillers })}
          />
        )}
      </section>

      <section>
        <h2>Megjelenés</h2>
        <Field label="Téma">
          <Segments<Theme>
            label="Téma"
            value={device.theme}
            onChange={(theme) => set({ theme })}
            options={{ dark: "Sötét", light: "Világos", system: "Rendszer" }}
          />
        </Field>
        <Field label="A jelző helye" hint="Diktálás közben ez mutatja, hogy hallak.">
          <Segments<PillPosition>
            label="A jelző helye"
            value={device.pillPosition}
            onChange={(pillPosition) => set({ pillPosition })}
            options={{ bottom: "Lent", top: "Fent" }}
          />
        </Field>
        <Switch
          label="Hangjelzés"
          hint="Halk hang a felvétel elején és végén."
          checked={device.sounds}
          onChange={(sounds) => set({ sounds })}
        />
      </section>

      <section>
        <h2>Adatok és indulás</h2>
        <Switch
          label="Előzmények mentése"
          hint="Csak a szöveget őrzöm meg, a hangot soha."
          checked={device.saveHistory}
          onChange={(saveHistory) => set({ saveHistory })}
        />
        {device.saveHistory && (
          <Field label="Megőrzés" hint="Rövidebb időre váltva a régebbieket azonnal törlöm.">
            <select
              aria-label="Megőrzés"
              value={device.keepDays}
              onChange={(e) => set({ keepDays: Number(e.target.value) })}
            >
              <option value={0}>Amíg nem törlöm</option>
              <option value={90}>90 nap</option>
              <option value={30}>30 nap</option>
              <option value={7}>7 nap</option>
            </select>
          </Field>
        )}
        <Switch
          label="Indulás a rendszerrel"
          hint="Ablak nélkül, a tálcán indulok."
          checked={about.autostart}
          onChange={(on) => void setAutostart(on).then(() => props.onAutostart(on), fail)}
        />
      </section>
      <p className="version">Vowelflow {about.version}</p>
    </Page>
  );
}

function MicTest({ fail }: { fail: (e: unknown) => void }) {
  const [running, setRunning] = useState(false);
  const [level, setLevel] = useState(0);
  const [heard, setHeard] = useState(false);
  // Az eszköz megnyitása másodpercekig is tarthat.
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const stops = [
      onMicLevel((rms) => {
        setOpen(true);
        setLevel(Math.min(1, Math.sqrt(rms) * 2.6));
        if (rms > 0.01) setHeard(true);
      }),
      onMicTestEnd((error) => {
        setRunning(false);
        setLevel(0);
        if (error) fail(error);
      }),
    ];
    return () => {
      void micTest(false);
      stops.forEach((s) => void s.then((stop) => stop()));
    };
  }, []);
  const toggle = () => {
    if (!running) setHeard(false);
    setOpen(false);
    setLevel(0);
    setRunning(!running);
    void micTest(!running).catch(fail);
  };
  return (
    <Field
      label="Mikrofonpróba"
      hint={
        running
          ? !open ? "Megnyitom a mikrofont…" : heard ? "Jól hallak." : "Mondj valamit."
          : heard ? "Jól hallottalak." : "Nem veszek fel semmit, csak a hangerőt mutatom."
      }
    >
      <span className="mic-test">
        {running && (
          <span className="meter" role="meter" aria-label="Hangerő" aria-valuenow={Math.round(level * 100)}>
            {Array.from({ length: 12 }, (_, i) => <i key={i} data-on={level * 12 > i || undefined} />)}
          </span>
        )}
        <button type="button" onClick={toggle}>{running ? "Leállítás" : "Kipróbálom"}</button>
      </span>
    </Field>
  );
}
