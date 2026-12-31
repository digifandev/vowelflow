{
  // Minden mondat szavanként: [ahogy hangzik, ahogy leírja]; ahol nincs pár, ott a kettő azonos.
  const samples = [
    ["WhatsApp", [["küld", "Küldd"], "el a fájlt", ["vatszeppon,", "WhatsAppon,"], ["léci", "légyszi."]]],
    ["ChatGPT", [["kérdezd", "Kérdezd"], "meg a", ["csetdzsípítít", "ChatGPT-t"], ["erről", "erről!"]]],
    ["Pizza", [["rendeltem", "Rendeltem"], "egy", ["piccát", "pizzát"], "és egy", ["kóka kólát", "Coca-Colát."]]],
    ["YouTube", [["tedd", "Tedd"], "fel a videót a", ["jutyúbra", "YouTube-ra!"]]],
  ];
  const words = [
    ["vatszeppon", "WhatsApp", "on"], ["jutyúbra", "YouTube", "-ra"], ["csetdzsípítíhez", "ChatGPT", "-hez"],
    ["fészbukkal", "Facebook", "kal"], ["ájfónon", "iPhone", "-on"], ["gúgl drájvra", "Google Drive", "-ra"],
    ["blútúsz", "Bluetooth", ""], ["szkrínsotot", "screenshot", "ot"], ["szécsényi tér", "Széchenyi tér", ""],
  ];
  const el = (tag, text) => Object.assign(document.createElement(tag), { textContent: text });
  document.getElementById("words").append(...words.map(([said, stem, suffix]) => {
    const row = document.createElement("div"), right = el("dd", stem);
    right.append(el("b", suffix));
    row.append(el("dt", `„${said}”`), right);
    return row;
  }));

  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const text = document.getElementById("text"), sun = document.querySelector("#sun > path");
  let current = 0, timers = [], power = 0.35, target = 0.35;

  // A nap a hang: függőleges oszlopok, amelyek együtt egy korongot adnak ki.
  const BARS = 17, R = 288, STEP = (2 * R) / BARS;
  const draw = (time) => {
    let d = "";
    for (let i = 0; i < BARS; i++) {
      const x = STEP * (i + 0.5) - R;
      const pulse = Math.sin(time * 5.1 + i * 1.7) * 0.6 + Math.sin(time * 7.7 - i * 2.3) * 0.4;
      const top = 388 - Math.sqrt(R * R - x * x) * (1 - 0.17 * power * (1 + pulse));
      d += `M${(300 + x).toFixed(1)} ${top.toFixed(1)}V460`;
    }
    sun.setAttribute("d", d);
  };

  const show = (i, instant) => {
    current = i;
    timers.forEach(clearTimeout);
    timers = [];
    buttons.forEach((b, k) => b.setAttribute("aria-pressed", k === i));
    const swaps = [];
    text.replaceChildren(...samples[i][1].flatMap((part) => {
      if (typeof part === "string") return [`${part} `];
      const word = el("b", part[instant ? 1 : 0]);
      if (instant) word.className = "right";
      if (!instant) swaps.push([word, part[1]]);
      return [word, " "];
    }));
    target = instant ? 0.35 : 1;
    swaps.forEach(([word, right], k) => timers.push(setTimeout(() => {
      word.textContent = right;
      word.className = "right";
      if (k === swaps.length - 1) target = 0.35;
    }, 1500 + k * 420)));
  };
  const buttons = samples.map(([name], i) => {
    const button = el("button", name);
    button.type = "button";
    button.onclick = () => {
      clearInterval(rotation);
      show(i, calm);
    };
    return button;
  });
  document.getElementById("samples").append(...buttons);

  let visible = true, frame = 0, odd = false;
  const tick = (now) => {
    odd = !odd;
    if (odd) {
      power += (target - power) * 0.08;
      draw(now / 1000);
    }
    frame = visible && !document.hidden ? requestAnimationFrame(tick) : 0;
  };
  const wake = () => {
    if (visible && !document.hidden && !frame && !calm) frame = requestAnimationFrame(tick);
  };
  // Az első pillanatban már a kész mondat látszik.
  show(0, true);
  draw(1);
  const rotation = calm ? 0 : setInterval(() => visible && !document.hidden && show((current + 1) % samples.length), 6500);
  const watcher = new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    document.querySelector(".hero").classList.toggle("still", !visible);
    wake();
  });
  watcher.observe(document.querySelector(".hero"));
  document.addEventListener("visibilitychange", wake);
  wake();
}

// Képernyőképek: lapfülekkel váltható oldalak, sötét és világos témában.
{
  const SCREENS = {
    diktalas: ["Diktálás oldala felvétel közben: hanghullám, stílusválasztó és a legutóbbi szövegek", "Itt látod, hogy hall téged, és itt váltasz levél, csevegés és kód stílus között."],
    elozmenyek: ["Előzmények oldala: keresőmező, alatta napokra bontva a leírt szövegek", "Minden, amit diktáltál, napokra bontva. Kereshetsz, javíthatsz, vagy újra kimásolhatod."],
    sablonok: ["Szótár oldala: sablon felvétele, alatta egy aláírás és egy cím", "Adj nevet egy szövegnek, és elég a nevét kimondanod."],
    statisztika: ["Statisztika oldala: megspórolt idő, összesítések és napi oszlopdiagram", "A számok is csak a gépeden vannak. A képen példaadatok láthatók."],
  };
  const tabs = [...document.querySelectorAll("[role=tab]")];
  const light = document.getElementById("light"), shot = document.getElementById("shot");
  const caption = document.getElementById("caption"), panel = document.getElementById("screen");
  let name = "diktalas", turn = 0;
  const source = (n) => `kepek/${n}-${light.checked ? "light" : "dark"}.webp`;
  const show = async () => {
    const mine = ++turn, next = new Image();
    tabs.forEach((t) => {
      const on = t.id === `tab-${name}`;
      t.setAttribute("aria-selected", on);
      t.tabIndex = on ? 0 : -1;
    });
    panel.setAttribute("aria-labelledby", `tab-${name}`);
    caption.textContent = SCREENS[name][1];
    next.src = source(name);
    shot.classList.add("swap");
    await Promise.all([next.decode().catch(() => {}), new Promise((r) => setTimeout(r, 160))]);
    if (mine !== turn) return;
    shot.src = next.src;
    shot.alt = `A Vowelflow ${SCREENS[name][0]}`;
    shot.classList.remove("swap");
  };
  tabs.forEach((tab, i) => {
    tab.onclick = () => {
      name = tab.id.slice(4);
      show();
    };
    tab.onkeydown = (e) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
      if (!step) return;
      const to = tabs[(i + step + tabs.length) % tabs.length];
      to.focus();
      to.click();
    };
  });
  light.onchange = show;
}
