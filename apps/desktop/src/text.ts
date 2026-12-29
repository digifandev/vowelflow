import type { Entry } from "./api";

export const wordCount = (text: string) => text.split(/\s+/).filter(Boolean).length;
export const seconds = (ms: number) => (ms / 1000).toFixed(1).replace(".", ",");
export const number = (n: number) => Math.round(n).toLocaleString("hu-HU");

export function minutes(ms: number) {
  const total = Math.round(ms / 60_000);
  if (total < 1) return ms > 0 ? "< 1 perc" : "0 perc";
  if (total < 60) return `${total} perc`;
  return `${Math.floor(total / 60)} óra${total % 60 ? ` ${total % 60} perc` : ""}`;
}

export const clock = (at: number) =>
  new Date(at).toLocaleTimeString("hu-HU", { hour: "2-digit", minute: "2-digit" });

/** Helyi naptári nap kezdete, `back` nappal korábban. */
export function dayStart(at: number, back = 0) {
  const d = new Date(at);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() - back).getTime();
}

export function dayName(at: number) {
  const day = dayStart(at);
  if (day === dayStart(Date.now())) return "Ma";
  if (day === dayStart(Date.now(), 1)) return "Tegnap";
  const d = new Date(at);
  const year = d.getFullYear() === new Date().getFullYear() ? undefined : "numeric";
  return d.toLocaleDateString("hu-HU", { year, month: "long", day: "numeric", weekday: "long" });
}

/** Ékezetek és kis-nagybetűk nélkül hasonlítunk; a hossz nem változik, így kiemelni is lehet. */
export const fold = (text: string) =>
  Array.from(text, (c) => c.normalize("NFD")[0].toLowerCase().slice(0, 1).padEnd(c.length, " ")).join("");

export type ExportFormat = "txt" | "md" | "csv";

export function exportText(entries: Entry[], format: ExportFormat) {
  const stamp = (e: Entry) => new Date(e.at).toLocaleString("hu-HU");
  if (format === "csv") {
    const cell = (s: string) => `"${s.replaceAll('"', '""')}"`;
    const rows = entries.map((e) => [cell(stamp(e)), cell(e.text), e.starred ? "igen" : "nem"].join(";"));
    // A BOM miatt az Excel is jól olvassa az ékezeteket.
    return `\uFEFF${["Időpont;Szöveg;Megjelölt", ...rows].join("\r\n")}\r\n`;
  }
  if (format === "md") {
    let day = "";
    const parts = entries.map((e) => {
      const name = new Date(e.at).toLocaleDateString("hu-HU");
      const head = name === day ? "" : `## ${name}\n\n`;
      day = name;
      return `${head}**${clock(e.at)}**${e.starred ? " ★" : ""}\n\n${e.text}\n`;
    });
    return `# Vowelflow-előzmények\n\n${parts.join("\n")}`;
  }
  return entries.map((e) => `${stamp(e)}\r\n${e.text.replaceAll("\n", "\r\n")}\r\n`).join("\r\n");
}
