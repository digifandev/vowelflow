/** Tintavonal: a hang erejét egyetlen, folyamatos tollvonásként rajzolja ki. */
export function createInk(canvas: HTMLCanvasElement) {
  const POINTS = 48;
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const levels = new Array<number>(POINTS).fill(0);
  let target = 0;
  let current = 0;
  let active = false;
  let frame = 0;
  let tick = 0;

  const draw = () => {
    const { clientWidth: w, clientHeight: h } = canvas;
    const scale = devicePixelRatio;
    if (canvas.width !== Math.round(w * scale) || canvas.height !== Math.round(h * scale)) {
      canvas.width = Math.round(w * scale);
      canvas.height = Math.round(h * scale);
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    ctx.clearRect(0, 0, w, h);
    ctx.lineCap = ctx.lineJoin = "round";
    ctx.lineWidth = Math.max(1.75, h / 34);
    ctx.strokeStyle = getComputedStyle(canvas).color;
    const x = (i: number) => 3 + (i / (POINTS - 1)) * (w - 6);
    const y = (i: number) => h / 2 + (i % 2 ? 1 : -1) * levels[i] * (h / 2 - 4);
    ctx.beginPath();
    ctx.moveTo(x(0), y(0));
    for (let i = 1; i < POINTS; i++) {
      ctx.quadraticCurveTo(x(i - 1), y(i - 1), (x(i - 1) + x(i)) / 2, (y(i - 1) + y(i)) / 2);
    }
    ctx.stroke();
  };

  const loop = () => {
    // Minden harmadik képkocka elég egy tollvonáshoz, és kíméli a gyenge processzort.
    if (tick++ % 3 === 0) {
      current += (target - current) * 0.5;
      levels.push(active ? current : 0);
      levels.shift();
      draw();
    }
    const settled = !active && levels.every((l) => l < 0.004);
    frame = settled ? 0 : requestAnimationFrame(loop);
  };

  draw();
  return {
    setActive(on: boolean) {
      active = on;
      target = 0;
      if (calm) {
        levels.fill(0);
        draw();
      } else if (!frame) frame = requestAnimationFrame(loop);
    },
    /** A beszéd RMS-e jellemzően 0,005–0,2; gyökös skálán jobban látszik. */
    setLevel(rms: number) {
      target = Math.min(1, Math.sqrt(rms) * 2.4);
      if (calm && active) {
        levels.fill(target);
        draw();
      }
    },
    stop: () => cancelAnimationFrame(frame),
  };
}
