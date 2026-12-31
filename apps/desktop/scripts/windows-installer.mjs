// A windowsos telepítő elkészítése: npm run installer
// A felismerőnek kell a Visual C++ futtatókönyvtára, ami egy friss Windowson nincs ott,
// ezért a Build Tools terjeszthető fájljait a program mellé csomagoljuk.
import { execFileSync, execSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const desktop = dirname(dirname(fileURLToPath(import.meta.url)));
const root = join(desktop, "../..");
const out = join(desktop, "src-tauri/release");
mkdirSync(out, { recursive: true });

const vswhere = join(process.env["ProgramFiles(x86)"], "Microsoft Visual Studio/Installer/vswhere.exe");
const vs = execFileSync(vswhere, ["-latest", "-all", "-products", "*", "-property", "installationPath"], { encoding: "utf8" }).trim();
const redist = join(vs, "VC/Redist/MSVC");
const version = readdirSync(redist).filter((v) => /^\d/.test(v) && existsSync(join(redist, v, "x64")))
  .sort((a, b) => a.localeCompare(b, "en", { numeric: true })).at(-1);
const x64 = join(redist, version, "x64");
for (const dir of readdirSync(x64).filter((d) => /\.(CRT|OpenMP)$/.test(d)))
  for (const file of ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll", "vcomp140.dll"])
    if (existsSync(join(x64, dir, file))) copyFileSync(join(x64, dir, file), join(out, file));

// A beépített részek licencei, az azonos szövegek összevonva.
const metadata = JSON.parse(execFileSync(
  "cargo", ["metadata", "--locked", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"],
  { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 },
));
const parts = metadata.packages.filter((p) => p.source)
  .map((p) => ({ name: `${p.name} ${p.version}`, license: p.license, url: p.repository, dir: dirname(p.manifest_path) }));
for (const name of ["react", "react-dom", "scheduler", "@tauri-apps/api"]) {
  const dir = join(desktop, "node_modules", name);
  const p = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  parts.push({ name: `${name} ${p.version}`, license: p.license, url: p.homepage, dir });
}
const texts = new Map();
for (const part of parts)
  for (const file of readdirSync(part.dir).filter((f) => /^(licen[sc]e|copying|notice|unlicense)/i.test(f))) {
    let text;
    try { text = readFileSync(join(part.dir, file), "utf8").replace(/\r/g, "").trim(); } catch { continue; }
    texts.set(text, [...(texts.get(text) ?? []), part.name]);
  }
const line = `\n\n${"=".repeat(80)}\n\n`;
writeFileSync(join(out, "LICENCEK.txt"), "\ufeff" + [
  "Vowelflow\n\n" + readFileSync(join(root, "LICENSE"), "utf8").trim(),
  "Magyar szólista: a FrequencyWords (https://github.com/hermitdave/FrequencyWords) OpenSubtitles 2018-as\n" +
  "listájából készült, szűrve és átalakítva. Licence: CC BY-SA 4.0,\nhttps://creativecommons.org/licenses/by-sa/4.0/",
  "Tulajdonnevek listája (nevek.txt): a Magyar Ispell 1.9 helyesírási szótárból készült, (c) Németh László és\n" +
  "Godó Ferenc, 2025, http://magyarispell.sf.net. Licence: MPL 2.0, https://mozilla.org/MPL/2.0/\n" +
  "Forrása: https://github.com/digifandev/vowelflow/blob/main/crates/hangtoll-core/data/nevek.txt",
  ...["Figtree", "Gabarito"].map((font) => readFileSync(join(root, `apps/desktop/src/fonts/OFL-${font}.txt`), "utf8").trim()),
  "Microsoft Visual C++ futtatókönyvtár (msvcp140, vcomp140, vcruntime140): a Microsoft terjeszthető fájljai.",
  "Felhasznált könyvtárak:\n\n" + parts.map((p) => `${p.name} | ${p.license} | ${p.url ?? ""}`).join("\n"),
  ...[...texts].map(([text, names]) => `${[...new Set(names)].join(", ")}\n\n${text}`),
].join(line));

// A fordító gépének útvonalai (és bennük a felhasználónév) ne kerüljenek a programba.
const flags = [homedir(), root].map((path, i) => `--remap-path-prefix=${path}=${["home", "vowelflow"][i]}`);
execSync("npx tauri build --bundles nsis --config src-tauri/tauri.release.conf.json", {
  cwd: desktop, stdio: "inherit", env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join("\x1f") },
});
