<p align="center"><img src="apps/desktop/src-tauri/icons/128x128@2x.png" width="112" alt="A Vowelflow logója"></p>

<h1 align="center">Vowelflow</h1>

<p align="center">Beszélsz, leírja. Ingyenes diktálás bármelyik programba, a saját gépeden.</p>

<p align="center">
  <a href="https://vowelflow.web.app"><b>Weboldal</b></a> ·
  <a href="https://github.com/digifandev/vowelflow/releases/latest"><b>Letöltés Windowsra</b></a>
</p>

> **English:** Vowelflow is a free, open-source push-to-talk dictation app for Windows. It runs locally and
> is tuned for Hungarian: it turns phonetically transcribed foreign words back into their correct
> spelling. The interface and the documentation are in Hungarian.

<p align="center"><img src="docs/kepernyokep.webp" width="820" alt="A Vowelflow Diktálás oldala felvétel közben"></p>

Lenyomod a gyorsbillentyűt, beszélsz, elengeded, és a szöveg megjelenik ott, ahol a kurzor áll.

- **Helyben fut.** Egyszer letölti a beszédfelismerőt (425 MB), utána internet sem kell. Nincs fiók,
  előfizetés vagy telemetria.
- **Ismeri a magyar kiejtést.** A „vatszeppon” szóból WhatsAppon lesz, a „jutyúbra” szóból YouTube-ra.
  A mondatokat és a tulajdonneveket nagybetűvel kezdi.
- **Tanul a javításaidból.** Ha egyszer kijavítasz egy félrehallott nevet, legközelebb felismeri.
- **Emlékszik.** Az előzményekben ékezetek nélkül is kereshetsz, csillaggal jelölhetsz, és fájlba is
  mentheted őket. Csak a szöveg marad meg, csak a gépeden, és a mentés kikapcsolható.
- **Sablonok és hangparancsok.** Az „aláírásom” szóból egész aláírás lesz, az „új sor” pedig sortörés.
- **Megőrzi a vágólapot.** A korábban másolt szöveg vagy kép a beillesztés után is megmarad.
- **Kis gépre készült.** Egy 4 GB memóriás, Intel N100-as gépen fejlesztjük.

## Állapot

Korai változat (0.3.1). Windowsra van telepítő, Linuxra egyelőre forrásból kell lefordítani.

| Rendszer | Állapot |
|---|---|
| Windows 11 | működik |
| Linux | a kódja megvan, de még nincs kipróbálva |
| Android, iOS | tervben |

## Telepítés Windowsra

1. Töltsd le a `Vowelflow_0.3.1_x64-setup.exe` fájlt a
   [legújabb kiadásból](https://github.com/digifandev/vowelflow/releases/latest).
2. Indítsd el. Rendszergazdai jog nem kell hozzá.
3. A program első indításakor töltsd le a beszédfelismerőt (425 MB).

A telepítő nincs digitálisan aláírva, ezért a Windows figyelmeztetést mutathat. Csak akkor folytasd
(**További információ → Futtatás mindenképpen**), ha a fájlt a fenti oldalról töltötted le. A
SHA-256 ellenőrzőösszeg a kiadás leírásában van.

## Fordítás forrásból

Szükséges:

- [Rust](https://rustup.rs) (stable) és [Node.js](https://nodejs.org) 22 vagy újabb
- **Windowson:** Visual Studio Build Tools, C++ eszközökkel
- **Debianon és Ubuntun:**
  `sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev libxdo-dev`

```
git clone https://github.com/digifandev/vowelflow.git
cd vowelflow/apps/desktop
npm install
npm run tauri dev
```

Az első fordítás kisebb gépen hosszú. 4 GB memóriánál állítsd be előtte a `CARGO_BUILD_JOBS=2`
környezeti változót. Windowson rövid útvonalra klónozz, mert egyes eszközök 260 karakter felett hibáznak.

## Használat

1. Az első indításkor töltsd le a beszédfelismerőt az ablakban lévő gombbal.
2. Kattints oda, ahová írni szeretnél.
3. Tartsd lenyomva a `Ctrl+Shift+Szóköz` billentyűket, beszélj, majd engedd el.

A gyorsbillentyű átállítható, és ki-be kapcsolós módban is működik. Az ablak bezárása után a program a
tálcán fut tovább. Ha félrehallott valamit, a szöveg alatti ceruza gombbal kijavíthatod, és megjegyzi.

| Oldal | Mire való |
|---|---|
| Diktálás | próbafelvétel, stílusváltás (levél, csevegés, kód), a legutóbbi szövegek |
| Előzmények | keresés, megjelölés, javítás, mentés szövegként, Markdownként vagy CSV-ben |
| Szótár | saját szavak, sablonok, hangparancsok |
| Statisztika | leírt szavak naponta, becsült megspórolt idő |
| Beállítások | gyorsbillentyűk, leállás csendnél, eldobás Esc-kel, mikrofonpróba, téma, hangjelzés, indulás a rendszerrel, megőrzési idő |

Hangparancsok (alapból kikapcsolva, a Szótár oldalon kapcsolhatók be): új sor, új bekezdés, vessző,
kérdőjel, felkiáltójel, kettőspont, pontosvessző, gondolatjel.

Az ablakban a `Ctrl+1`–`Ctrl+5` az oldalak között vált, a `Ctrl+F` a keresőbe visz.

A futó program parancssorból is vezérelhető:

| Kapcsoló | Hatás |
|---|---|
| `--toggle` | elindítja vagy leállítja a felvételt |
| `--cancel` | eldobja a folyamatban lévő felvételt |
| `--hidden` | ablak nélkül indul |

A program parancsa telepítés után `vowelflow`, fejlesztés közben `hangtoll-desktop`. Wayland alatt a
`vowelflow --toggle` parancsot kösd a rendszer saját gyorsbillentyűjéhez.

## Pontosság

Nem hibátlan, ezért küldés előtt érdemes átfutni a szöveget. A hibásan leírt szavak aránya a saját méréseinkben:

| Minta | Kiejtési javítás nélkül | Javítással |
|---|---|---|
| Tiszta géphang, 40 mondat (a szabályok ezen készültek) | 12,0% | 1,7% |
| 40 új mondat géphanggal, első mérés | 18,6% | 15,6% |
| Emberi felolvasás, 67 felvétel (FLEURS) | 13,7% | 13,3% |

A géphangos sorokat még a 0.2-es változat felismerőjével mértük, az utolsót a mostanival; a régivel ez 17,7% volt.

A felismerő 25 európai nyelvet ismer, a kiejtés szerinti javítás magyarul működik.

## Fejlesztőknek

A kódban a korábbi munkanév, a `hangtoll` szerepel.

| Mappa | Tartalom |
|---|---|
| `crates/hangtoll-core` | a felülettől független mag: hang, felismerés, javítás, formázás |
| `crates/hangtoll-cli` | parancssori eszköz hibakereséshez és méréshez |
| `apps/desktop` | asztali program (Tauri 2, React, TypeScript) |
| `web` | a [weboldal](https://vowelflow.web.app), építési lépés nélkül |
| `tools` | a szó- és névlista előállítása |

```
cargo test -p hangtoll-core
cargo run -p hangtoll-cli -- devices
cargo run -p hangtoll-cli -- install modell
cargo run -p hangtoll-cli -- file modell felvetel.wav
```

A felület böngészőben is fut, példaadatokkal: `npm run dev`, majd `http://localhost:5183`. A
`?theme=light`, `?empty`, `?setup` és `?outdated` paraméter más-más állapotot mutat.

Windowsos telepítő: `npm run installer` az `apps/desktop` mappában.

A `file` parancs 16 kHz-es, mono WAV-fájlt vár. Új kiejtési szabályt a
[`kiejtes.txt`](crates/hangtoll-core/data/kiejtes.txt) fájlba lehet felvenni. A felépítésről és a
döntésekről az [architektúra-leírás](docs/ARCHITECTURE.md) szól.

A beállítások helye Windowson `%APPDATA%\org.hangtoll.desktop\settings.json`, Linuxon
`~/.config/org.hangtoll.desktop/settings.json`. Ugyanitt van az előzmény (`history.jsonl`) és a
statisztika (`stats.json`).

## Privacy and code signing policy

This program will not transfer any information to other networked systems unless specifically requested by the user
or the person installing or operating it. It has no telemetry; the only download is the speech recogniser, started by
the user. See the [privacy policy](https://vowelflow.web.app/adatvedelem.html#privacy).

Releases are not signed yet; we are applying to the SignPath Foundation. The
[code signing policy](https://vowelflow.web.app/adatvedelem.html#code-signing-policy) describes the roles and the
build process. Installers are built by [GitHub Actions](https://github.com/digifandev/vowelflow/actions).

## Licenc

A program kódja [MIT](LICENSE) licencű. Más licencű részek:

- **Magyar szólista** (`crates/hangtoll-core/data/szavak.txt`):
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). A
  [FrequencyWords](https://github.com/hermitdave/FrequencyWords) OpenSubtitles 2018-as listájából
  készült, szűrve és átalakítva.
- **Tulajdonnevek** (`crates/hangtoll-core/data/nevek.txt`): a [Magyar Ispell](http://magyarispell.sf.net) 1.9
  szótárból készült, © Németh László és Godó Ferenc, [MPL 2.0](https://mozilla.org/MPL/2.0/).
- **Beszédfelismerő modell** (külön töltődik le): Moondream
  [Parakeet Ultra](https://huggingface.co/moondream/parakeet-ultra), az NVIDIA
  [Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) továbbtanított változata,
  [ggml formátumban](https://huggingface.co/jjerphan/moondream-parakeet-ggml). CC BY 4.0.
- **Betűtípusok** (`apps/desktop/src/fonts`, `web/fonts`): Figtree és Gabarito, SIL Open Font License 1.1.
- **Futtatókönyvtár** (külön töltődik le): [whisper.cpp](https://github.com/ggml-org/whisper.cpp), MIT.
