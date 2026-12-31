// A tulajdonnevek megjelölése a magyar helyesírási szótár alapján. Futtatás: node nevek.mjs SZÓTÁRMAPPA
// A mappában a LibreOffice hu_HU.aff és hu_HU.dic fájlja legyen, mellette `npm i hunspell-asm`.
// Név az a szó, amely kisbetűvel helytelen, nagybetűvel helyes: „budapesten” igen, „budapesti” nem.
import fs from "fs";
import { createRequire } from "module";
import path from "path";
const dir = path.resolve(process.argv[2]);
const { loadModule } = createRequire(dir + "/")("hunspell-asm");
const DATA = new URL("../crates/hangtoll-core/data/", import.meta.url);

// Idegen köznevek, félrehallások, ritka nevekkel egybeeső szavak: ezek maradjanak kisbetűsek.
const NOT = new Set(`air aka back band bass bay beszéi bitter boyle bush che claus cook coop dar dehát dell ders dick doll
don dragon field ft fitz grál grált hell holder homo horn just kol kung lang las last lau los mac mack mao marc mata may
merci mercy mme mono mr mrs mylord nak né office pa pat paulo plaza python ray red ressler ré saint sal salt san sand say
sir suki sun tango than times tower voit vogel new puerto rio monte buenos sierra swift singer springer tell turner winter
wolf stark steiner rama levi lara maine long louis max matty chen chet costa bala beck berg bud kia kiss janus arlót ságot
hirek hires hirt hüvös kepes szinű kelle lalit pekár basic basst excel barta parma kabul marga marek makai király trunk
split folly modok retek pick stock junk hooke hooket polót lolát kaba tikos logo stokes strauss klein kern jung lear leek
katám andit bonn beer drag basch hera kupa rico nobel erőss papir mata`.split(/\s+/));
// A legfeljebb négybetűs, ritka alakok közül csak ezek.
const SHORT = new Set(`aba adél alex ali alíz anna antal aldi andi arti audi béla béni bécs bea berti beus bori buda csaba
dani dóra dóri dóci dömé duna edit edina elek ella elza emil emma enid erik erna éva ágnes ákos áron ádám fiat gabi géza
gina gréta gyula hugó ida ignác igor ildi imre inez irak irán irma irén iza izland iván jani jenő jóska józsi judit
jázmin kata kati kína kuba kitti lali laci lajos léna lidl lili lilla lola lujza maja máté márk márta mari máli milán
misi móni nóra nóri norbi oslo olga orsi ottó pali pál pest peru peti petra pisti prága réka rita róbert róma robi rudi
sára sony tamás teri tibi tibor timi tímea tina tisza toma tomi tóni ulla vali vera viki vili zala zita zoli zoé zsolt
ázsia örs ödön`.split(/\s+/));
// Kisbetűvel is értelmes, de a gyakorlatban mindig névként mondott szavak, és a köztük lévő kivételek.
const ALWAYS = `szeged nyíregyháza pécs győr tatabánya eger dunakeszi hódmezővásárhely ózd vác hajdúböszörmény
kiskunfélegyháza szentes siófok hévíz zugló alföld arad varsó helsinki árpád elemér erika györgyi hajnalka levente luca alíz
ernő veronika boglárka piroska tünde ági`.split(/\s+/);
const FORMS = new Set("japánba japánban japánból".split(" "));
const NEVER = new Set("egeret egerek egerem".split(" "));
// Csak tiszta esetragok: a képzett alak („londoni”, „pestis”) nem név.
const CASE = `t ot et öt at n on en ön ra re ba be ban ben ból ből ról ről tól től hoz hez höz nál nél nak nek val vel ig ért ék é`.split(" ");
const isCase = (r) => CASE.includes(r) || /^([bcdfghjklmnprstvzxw])\1?[ae]l$/.test(r) || /^(ssz|nny|ggy|ccs|zzs|lly|tty)[ae]l$/.test(r);

const m = await loadModule();
const h = m.create(m.mountBuffer(fs.readFileSync(dir + "/hu_HU.aff"), "a"), m.mountBuffer(fs.readFileSync(dir + "/hu_HU.dic"), "d"));
const cap = (s) => s[0].toUpperCase() + s.slice(1);
const stems = new Map();
for (const line of fs.readFileSync(dir + "/hu_HU.dic", "utf8").split(/\r?\n/)) {
  const s = line.split(/[/\t]/)[0].trim(), l = s.toLowerCase();
  if (/^\p{Lu}\p{L}*\p{Ll}\p{L}*$/u.test(s) && s.length > 2 && !NOT.has(l) && !h.spell(l)) stems.set(l, s);
}
for (const l of ALWAYS) stems.set(l, cap(l));
const always = new Set(ALWAYS);
const stemOf = (w) => {
  if (stems.has(w)) return w;
  for (let i = w.length - 1; i > 2; i--) {
    const a = w.slice(0, i), short = a.replace(/á$/, "a").replace(/é$/, "e").replace(/ó$/, "o");
    const s = stems.has(a) ? a : stems.has(short) ? short : null;
    if (s && isCase(w.slice(i))) return s;
  }
};
let marked = 0;
const words = fs.readFileSync(new URL("szavak.txt", DATA), "utf8").trim().split(/\r?\n/).map((l) => {
  const w = l.slice(0, -1), c = l.slice(-1), n = /\d/.test(c) ? +c : c.charCodeAt() - 97;
  const stem = stemOf(w);
  const name = FORMS.has(w) || stem && !NOT.has(w) && !NEVER.has(w)
    && (always.has(stem) || (stem.length > 4 || n > 1 || SHORT.has(stem)) && !h.spell(w) && h.spell(cap(w)));
  marked += name ? 1 : 0;
  return w + (name ? String.fromCharCode(97 + n) : n);
});
fs.writeFileSync(new URL("szavak.txt", DATA), words.join("\n") + "\n");
const list = [...stems].filter(([l]) => always.has(l) || l.length > 3 && (l.length > 4 || SHORT.has(l)));
list.sort((a, b) => Buffer.compare(Buffer.from(a[0]), Buffer.from(b[0])));
fs.writeFileSync(new URL("nevek.txt", DATA), list.map((x) => x[1]).join("\n") + "\n");
console.log(marked, "megjelölt alak,", list.length, "névtő");
