/**
 * A logó mozgásban: a hang ereje V alakban vándorló oszlopokat mozgat, amelyek jobbra
 * leírt sorrá simulnak. Ugyanez a rajz fut a weboldalon is.
 */
export function createWave(canvas: HTMLCanvasElement) {
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const REST = 0.34;
  let target = REST;
  let power = REST;
  let drift = 0;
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
    if (!ctx || !w) return;
    const stroke = Math.max(3, h * 0.085);
    const step = stroke * 1.9;
    const bars = Math.max(6, Math.floor((w * 0.62) / step));
    ctx.setTransform(scale, 0, 0, scale, 0, 0);
    ctx.clearRect(0, 0, w, h);
    ctx.lineCap = ctx.lineJoin = "round";
    ctx.lineWidth = stroke;
    ctx.strokeStyle = getComputedStyle(canvas).color;
    ctx.beginPath();
    const base = h * 0.64;
    for (let i = 0; i < bars; i++) {
      const fade = Math.min(1, (bars - i) / (bars * 0.45)) * power;
      const place = (((i - drift) % 6) + 6) % 6;
      const chevron = 1 - Math.abs(place - 3) / 1.5;
      const x = stroke / 2 + step * i;
      const y = base - chevron * h * 0.2 * fade;
      const half = Math.max(0.1, h * 0.25 * fade);
      ctx.moveTo(x, y - half);
      ctx.lineTo(x, y + half);
    }
    ctx.moveTo(stroke / 2 + step * bars, base);
    ctx.lineTo(w - stroke / 2, base);
    ctx.stroke();
  };

  const loop = () => {
    // Minden második képkocka elég, és kíméli a gyenge processzort.
    if (tick++ % 2 === 0) {
      power += (target - power) * 0.35;
      if (active) drift += 0.09;
      draw();
    }
    const settled = !active && Math.abs(power - target) < 0.004;
    frame = settled ? 0 : requestAnimationFrame(loop);
  };

  const resize = new ResizeObserver(draw);
  resize.observe(canvas);
  draw();
  return {
    setActive(on: boolean) {
      active = on;
      target = REST;
      if (calm) {
        power = REST;
        draw();
      } else if (!frame) frame = requestAnimationFrame(loop);
    },
    /** A beszéd RMS-e jellemzően 0,005–0,2; gyökös skálán jobban látszik. */
    setLevel(rms: number) {
      if (!active) return;
      target = Math.min(1, 0.28 + Math.sqrt(rms) * 2.4);
      if (calm) {
        power = target;
        draw();
      }
    },
    redraw: draw,
    stop() {
      resize.disconnect();
      cancelAnimationFrame(frame);
    },
  };
}
