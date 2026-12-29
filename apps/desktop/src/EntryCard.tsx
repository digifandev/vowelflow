import { useState, type ReactNode } from "react";
import type { Entry } from "./api";
import type { EntryActions } from "./App";
import { clock, seconds } from "./text";
import { ConfirmButton, IconButton } from "./ui";

/** `children`: a szöveg megjelenítése, ha a keresés kiemelést kér. */
export function EntryCard(props: { entry: Entry; actions: EntryActions; children?: ReactNode }) {
  const { entry, actions } = props;
  const [draft, setDraft] = useState<string | null>(null);
  const [learned, setLearned] = useState<string | null>(null);
  const [failed, setFailed] = useState<string | null>(null);

  if (draft !== null) {
    const save = () =>
      actions.fix(entry, draft.trim()).then((words) => {
        setLearned(words);
        setFailed(null);
        setDraft(null);
      }, (e) => setFailed(String(e)));
    return (
      <li className="entry-card" data-editing="">
        <textarea
          aria-label="Szöveg javítása"
          autoFocus
          rows={3}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") setDraft(null);
            if (e.key === "Enter" && e.ctrlKey && draft.trim()) void save();
          }}
        />
        <footer>
          <small role={failed ? "alert" : undefined}>
            {failed ?? "Írd át, amit félrehallottam, és megjegyzem."}
          </small>
          <div className="actions">
            <button type="button" onClick={() => setDraft(null)}>Mégse</button>
            <button type="button" className="primary" disabled={!draft.trim()} onClick={() => void save()}>
              Mentés
            </button>
          </div>
        </footer>
      </li>
    );
  }
  return (
    <li className="entry-card" data-starred={entry.starred || undefined}>
      <p>{props.children ?? entry.text}</p>
      <footer>
        <small role={learned !== null ? "status" : undefined}>
          {learned
            ? `Megtanultam: ${learned}`
            : learned === ""
              ? "Javítva. Gyakori szót nem tanulok meg, mert máshol hibát okozna."
              : `${clock(entry.at)} · ${seconds(entry.audioMs)} mp beszéd, ${seconds(entry.totalMs)} mp alatt leírva`}
          {entry.temporary && " · nincs elmentve"}
        </small>
        <div className="actions">
          <IconButton
            icon="star"
            label={entry.starred ? "Megjelölés levétele" : "Megjelölés"}
            pressed={entry.starred}
            onClick={() => actions.star(entry)}
          />
          <IconButton icon="edit" label="Javítás" onClick={() => setDraft(entry.text)} />
          <IconButton icon="copy" label="Másolás" onClick={() => actions.copy(entry)} />
          <ConfirmButton icon label="Törlés" confirm="Törlöd?" onConfirm={() => actions.remove(entry)} />
        </div>
      </footer>
    </li>
  );
}
