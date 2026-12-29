import { onCue, onDictation, type Phase } from "./api";
import { createWave } from "./wave";

const pill = document.getElementById("pill")!;
const label = document.getElementById("label")!;
const time = document.getElementById("time")!;
const wave = createWave(document.getElementById("wave") as HTMLCanvasElement);
let timer = 0;

const LABELS: Record<Phase, string> = {
  idle: "",
  recording: "Hallgatlak",
  transcribing: "Leírom…",
  formatting: "Leírom…",
  done: "Kész",
  error: "Hiba",
};

void onDictation((e) => {
  if (e.type === "level") return wave.setLevel(e.value);
  if (e.type !== "phase") return;
  pill.dataset.phase = e.phase;
  label.textContent = e.message ?? LABELS[e.phase];
  wave.setActive(e.phase === "recording");
  clearInterval(timer);
  if (e.phase === "recording") {
    const start = Date.now();
    const show = () => {
      const s = Math.floor((Date.now() - start) / 1000);
      time.textContent = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
    };
    show();
    timer = window.setInterval(show, 500);
  }
});

/** Rövid, halk hang; a magassága jelzi, hogy indul, kész vagy hiba történt. */
const TONES: Partial<Record<Phase, number[]>> = { recording: [523, 784], done: [784, 523], error: [247, 208] };
let audio: AudioContext | null = null;
void onCue((phase) => {
  const tones = TONES[phase];
  if (!tones) return;
  const ctx = (audio ??= new AudioContext());
  void ctx.resume();
  tones.forEach((frequency, i) => {
    const at = ctx.currentTime + i * 0.08;
    const tone = new OscillatorNode(ctx, { frequency });
    const gain = new GainNode(ctx, { gain: 0 });
    gain.gain.setValueAtTime(0, at);
    gain.gain.linearRampToValueAtTime(0.06, at + 0.012);
    gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.13);
    tone.connect(gain).connect(ctx.destination);
    tone.start(at);
    tone.stop(at + 0.14);
  });
});
