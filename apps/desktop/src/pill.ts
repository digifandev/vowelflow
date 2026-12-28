import { onDictation, type Phase } from "./api";
import { createInk } from "./ink";

const pill = document.getElementById("pill")!;
const label = document.getElementById("label")!;
const ink = createInk(document.getElementById("ink") as HTMLCanvasElement);

const LABELS: Record<Phase, string> = {
  idle: "",
  recording: "Hallgatlak",
  transcribing: "Leírom…",
  formatting: "Leírom…",
  done: "Kész",
  error: "Hiba",
};

void onDictation((e) => {
  if (e.type === "phase") {
    pill.dataset.phase = e.phase;
    label.textContent = e.message ?? LABELS[e.phase];
    ink.setActive(e.phase === "recording");
  } else if (e.type === "level") {
    ink.setLevel(e.value);
  }
});
