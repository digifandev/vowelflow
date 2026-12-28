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

Lenyomod a gyorsbillentyűt, beszélsz, elengeded, és a szöveg megjelenik ott, ahol a kurzor áll.

- **Helyben fut.** Egyszer letölti a beszédfelismerőt (365 MB), utána internet sem kell. Nincs fiók,
  előfizetés vagy telemetria.
- **Ismeri a magyar kiejtést.** A „vatszeppon” szóból WhatsAppon lesz, a „jutyúbra” szóból YouTube-ra.
- **Tanul a javításaidból.** Ha egyszer kijavítasz egy félrehallott nevet, legközelebb felismeri.
- **Megőrzi a vágólapot.** A korábban másolt szöveg vagy kép a beillesztés után is megmarad.
- **Kis gépre készült.** Egy 4 GB memóriás, Intel N100-as gépen fejlesztjük.

## Állapot

Korai változat (0.1.0). Windowsra van telepítő, Linuxra egyelőre forrásból kell lefordítani.

| Rendszer | Állapot |
|---|---|
| Windows 11 | működik |
| Linux | a kódja megvan, de még nincs kipróbálva |
| Android, iOS | tervben |

## Telepítés Windowsra

1. Töltsd le a `Vowelflow_0.1.0_x64-setup.exe` fájlt a
   [legújabb kiadásból](https://github.com/digifandev/vowelflow/releases/latest).
2. Indítsd el. Rendszergazdai jog nem kell hozzá.
3. A program első indításakor töltsd le a beszédfelismerőt (365 MB).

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
tálcán fut tovább. Ha félrehallott valamit, a **Legutóbbi szövegek → Javítás** gombbal taníthatod.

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
| Emberi felolvasás, 76 felvétel (FLEURS) | 17,8% | 17,2% |

A felismerő 25 európai nyelvet ismer, a kiejtés szerinti javítás magyarul működik.

## Fejlesztőknek

A kódban a korábbi munkanév, a `hangtoll` szerepel.

| Mappa | Tartalom |
|---|---|
| `crates/hangtoll-core` | a felülettől független mag: hang, felismerés, javítás, formázás |
| `crates/hangtoll-cli` | parancssori eszköz hibakereséshez és méréshez |
| `apps/desktop` | asztali program (Tauri 2, React, TypeScript) |

```
cargo test -p hangtoll-core
cargo run -p hangtoll-cli -- devices
cargo run -p hangtoll-cli -- install modell
cargo run -p hangtoll-cli -- file modell felvetel.wav
```

Windowsos telepítő: `npm run installer` az `apps/desktop` mappában.

A `file` parancs 16 kHz-es, mono WAV-fájlt vár. Új kiejtési szabályt a
[`kiejtes.txt`](crates/hangtoll-core/data/kiejtes.txt) fájlba lehet felvenni. A felépítésről és a
döntésekről az [architektúra-leírás](docs/ARCHITECTURE.md) szól.

A beállítások helye Windowson `%APPDATA%\org.hangtoll.desktop\settings.json`, Linuxon
`~/.config/org.hangtoll.desktop/settings.json`.

## Licenc

A program kódja [MIT](LICENSE) licencű. Más licencű részek:

- **Magyar szólista** (`crates/hangtoll-core/data/szavak.txt`):
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). A
  [FrequencyWords](https://github.com/hermitdave/FrequencyWords) OpenSubtitles 2018-as listájából
  készült, szűrve és átalakítva.
- **Beszédfelismerő modell** (külön töltődik le): NVIDIA
  [Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3), CC BY 4.0.
- **Futtatókönyvtár** (külön töltődik le): [whisper.cpp](https://github.com/ggml-org/whisper.cpp), MIT.
