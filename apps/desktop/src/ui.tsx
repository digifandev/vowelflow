import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";

const ICONS = {
  mic: "M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3ZM5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21",
  history: "M4 5v4.5h4.5M4.3 9.5A8.2 8.2 0 1 1 4 13M12 8v4.5l3 1.8",
  words: "M5 4.5h9.5A2.5 2.5 0 0 1 17 7v13H7.5A2.5 2.5 0 0 1 5 17.5ZM5 17.5A2.5 2.5 0 0 1 7.5 15H17M9 8.5h4M20 8v12",
  stats: "M5 20v-7M12 20V4M19 20v-11",
  settings: "M4 7h9M19 7h1M4 17h1M11 17h9M16 4.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5ZM8 14.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5Z",
  search: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13ZM15.3 15.3 20 20",
  star: "m12 3.8 2.5 5.2 5.7.8-4.1 4 1 5.7-5.1-2.7-5.1 2.7 1-5.7-4.1-4 5.7-.8Z",
  copy: "M9 9h9.5a1.5 1.5 0 0 1 1.5 1.5V19a1.5 1.5 0 0 1-1.5 1.5H10A1.5 1.5 0 0 1 8.5 19V9.5M15.5 6V5A1.5 1.5 0 0 0 14 3.5H5.5A1.5 1.5 0 0 0 4 5v8.5A1.5 1.5 0 0 0 5.5 15h.5",
  edit: "m14.5 5.5 4 4L8.5 19.5 4 20l.5-4.5ZM12.5 7.5l4 4",
  trash: "M4.5 7h15M9.5 7V4.5h5V7M6.5 7l.8 13h9.4l.8-13M10.3 11v5.5M13.7 11v5.5",
  check: "m5 12.5 4.5 4.5L19 7.5",
  download: "M12 4v11M7.5 11 12 15.5l4.5-4.5M5 20h14",
  alert: "M12 8v5M12 16.5v.1M12 3.5 2.8 19.5h18.4Z",
  close: "m6 6 12 12M18 6 6 18",
};
export type IconName = keyof typeof ICONS;

export function Icon({ name }: { name: IconName }) {
  return (
    <svg className="icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d={ICONS[name]} />
    </svg>
  );
}

export function Mark() {
  return (
    <svg className="mark" viewBox="75 109 362 294" aria-hidden="true">
      <path d="M100 134v112M178 200v112M256 266v112M334 200v112M412 134v112" />
    </svg>
  );
}

export function IconButton(props: {
  icon: IconName;
  label: string;
  onClick: () => void;
  pressed?: boolean;
}) {
  return (
    <button
      type="button"
      className="icon-button"
      aria-label={props.label}
      title={props.label}
      aria-pressed={props.pressed}
      onClick={props.onClick}
    >
      <Icon name={props.icon} />
    </button>
  );
}

/** Törléshez: az első kattintás csak rákérdez, és magától visszaáll. */
export function ConfirmButton(props: { label: string; confirm: string; icon?: boolean; onConfirm: () => void }) {
  const [asking, setAsking] = useState(false);
  useEffect(() => {
    if (!asking) return;
    const timer = setTimeout(() => setAsking(false), 4000);
    return () => clearTimeout(timer);
  }, [asking]);
  const compact = props.icon && !asking;
  return (
    <button
      type="button"
      className={asking ? "danger" : compact ? "icon-button" : undefined}
      aria-label={asking ? props.confirm : props.label}
      title={compact ? props.label : undefined}
      onBlur={() => setAsking(false)}
      onClick={() => {
        if (asking) props.onConfirm();
        setAsking(!asking);
      }}
    >
      {compact ? <Icon name="trash" /> : asking ? props.confirm : props.label}
    </button>
  );
}

export function Page(props: { title: string; intro?: ReactNode; actions?: ReactNode; children: ReactNode }) {
  return (
    <div className="page">
      <header className="page-head">
        <div>
          <h1>{props.title}</h1>
          {props.intro && <p>{props.intro}</p>}
        </div>
        {props.actions && <div className="actions">{props.actions}</div>}
      </header>
      {props.children}
    </div>
  );
}

export function Empty(props: { title: string; children: ReactNode; action?: ReactNode }) {
  return (
    <div className="empty">
      <Mark />
      <h3>{props.title}</h3>
      <p>{props.children}</p>
      {props.action}
    </div>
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

export function Field(props: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <div className="field">
      <span>
        {props.label}
        {props.hint && <small>{props.hint}</small>}
      </span>
      {props.children}
    </div>
  );
}

export function Segments<T extends string>(props: {
  label: string;
  value: T;
  options: Record<T, string>;
  onChange: (value: T) => void;
}) {
  const name = useId();
  return (
    <div className="choice" role="radiogroup" aria-label={props.label}>
      {(Object.keys(props.options) as T[]).map((key) => (
        <label key={key}>
          <input type="radio" name={name} checked={props.value === key} onChange={() => props.onChange(key)} />
          <span>{props.options[key]}</span>
        </label>
      ))}
    </div>
  );
}

export function Switch(props: {
  label: string;
  hint?: ReactNode;
  checked: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className="field">
      <span>
        {props.label}
        {props.hint && <small>{props.hint}</small>}
      </span>
      <input
        type="checkbox"
        role="switch"
        checked={props.checked}
        onChange={(e) => props.onChange(e.target.checked)}
      />
    </label>
  );
}

export function HotkeyField(props: { label: string; value: string | null; onChange: (hotkey: string) => void }) {
  const { value, onChange } = props;
  const [capturing, setCapturing] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const onKeyDown = (e: KeyboardEvent) => {
    if (!capturing) return;
    e.preventDefault();
    e.stopPropagation();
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
      ref={button}
      type="button"
      className="hotkey"
      data-capturing={capturing || undefined}
      aria-label={`${props.label}: ${value ?? "nincs"}. Módosítás`}
      onClick={() => setCapturing(true)}
      onBlur={() => setCapturing(false)}
      onKeyDown={onKeyDown}
    >
      {capturing ? "Nyomd le az új kombinációt" : value ? <Keys hotkey={value} /> : "Beállítás"}
    </button>
  );
}
