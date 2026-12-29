import { useState } from "react";
import { clearStats, type Hour } from "./api";
import { dayStart, minutes, number } from "./text";
import { ConfirmButton, Empty, Page } from "./ui";

const DAYS = 14;
/** Átlagos gépelési sebesség, ehhez mérjük a megspórolt időt. */
const TYPING_WPM = 40;

export function StatsView(props: { stats: Hour[]; cleared: () => void; fail: (e: unknown) => void }) {
  const perDay = new Map<number, Omit<Hour, "hour">>();
  for (const h of props.stats) {
    const day = dayStart(h.hour * 3_600_000);
    const d = perDay.get(day) ?? { words: 0, audioMs: 0, count: 0 };
    perDay.set(day, { words: d.words + h.words, audioMs: d.audioMs + h.audioMs, count: d.count + h.count });
  }
  const total = (key: "words" | "audioMs" | "count") => [...perDay.values()].reduce((n, d) => n + d[key], 0);
  const words = total("words");
  const spoken = total("audioMs");
  const saved = Math.max(0, (words / TYPING_WPM) * 60_000 - spoken);

  const now = Date.now();
  let streak = 0;
  // A mai nap még nem szakítja meg a sorozatot.
  for (let back = perDay.has(dayStart(now)) ? 0 : 1; perDay.has(dayStart(now, back)); back++) streak++;

  const days = Array.from({ length: DAYS }, (_, i) => {
    const at = dayStart(now, DAYS - 1 - i);
    return { at, words: perDay.get(at)?.words ?? 0, count: perDay.get(at)?.count ?? 0 };
  });

  return (
    <Page title="Statisztika" intro="Csak számokat őrzök, a szövegeid nélkül, és csak ezen a gépen.">
      {words === 0 ? (
        <Empty title="Az első diktálás után itt látod a számokat">
          Megmutatom, mennyit diktáltál, és nagyjából mennyi gépelést spóroltál.
        </Empty>
      ) : (
        <>
          <div className="headline">
            <p><strong>{minutes(saved)}</strong> gépelést spóroltál</p>
            <small>Becslés, percenként {TYPING_WPM} szavas gépeléshez mérve.</small>
          </div>
          <dl className="tiles">
            <div><dt>Leírt szavak</dt><dd>{number(words)}</dd></div>
            <div><dt>Beszéd</dt><dd>{minutes(spoken)}</dd></div>
            <div><dt>Diktálások</dt><dd>{number(total("count"))}</dd></div>
            <div><dt>Egymást követő napok</dt><dd>{number(streak)}</dd></div>
          </dl>
          <Chart days={days} />
          <section className="tail">
            <div>
              <h2>Számlálók nullázása</h2>
              <p>Az előzményeidet nem érinti.</p>
            </div>
            <ConfirmButton
              label="Nullázás"
              confirm="Biztosan nullázod?"
              onConfirm={() => void clearStats().then(props.cleared, props.fail)}
            />
          </section>
        </>
      )}
    </Page>
  );
}

function Chart({ days }: { days: { at: number; words: number; count: number }[] }) {
  const [active, setActive] = useState<number | null>(null);
  const top = niceTop(Math.max(...days.map((d) => d.words)));
  const date = (at: number) => new Date(at).toLocaleDateString("hu-HU", { month: "long", day: "numeric" });
  const shown = active === null ? null : days[active];
  return (
    <section>
      <h2>Szavak naponta</h2>
      <div className="chart" onPointerLeave={() => setActive(null)}>
        <span className="grid" style={{ bottom: "100%" }}>{number(top)}</span>
        <span className="grid" style={{ bottom: "50%" }}>{number(top / 2)}</span>
        {days.map((d, i) => (
          <button
            key={d.at}
            type="button"
            className="bar"
            data-active={active === i || undefined}
            aria-label={`${date(d.at)}: ${d.words} szó, ${d.count} diktálás`}
            onPointerEnter={() => setActive(i)}
            onFocus={() => setActive(i)}
            onBlur={() => setActive(null)}
          >
            <i style={{ height: `${(d.words / top) * 100}%` }} />
            <small>{new Date(d.at).getDate()}.</small>
          </button>
        ))}
        {shown && (
          <div className="tip" style={{ left: `${((active! + 0.5) / days.length) * 100}%`, bottom: `${(shown.words / top) * 100}%` }}>
            <b>{number(shown.words)} szó</b>
            <span>{date(shown.at)}, {shown.count} diktálás</span>
          </div>
        )}
      </div>
      <details>
        <summary>Ugyanez táblázatban</summary>
        <table>
          <thead><tr><th>Nap</th><th>Szó</th><th>Diktálás</th></tr></thead>
          <tbody>
            {days.toReversed().map((d) => (
              <tr key={d.at}><td>{date(d.at)}</td><td>{number(d.words)}</td><td>{number(d.count)}</td></tr>
            ))}
          </tbody>
        </table>
      </details>
    </section>
  );
}

/** Kerek felső érték, amelynek a fele is egész. */
function niceTop(max: number) {
  const size = 10 ** Math.floor(Math.log10(Math.max(10, max)));
  return [1, 2, 4, 6, 8, 10].map((n) => n * size).find((n) => n >= max)!;
}
