# Vowelflow – architektúra

A dokumentum a célt írja le. Ami **[kész]**, az már a kódban van, a többi terv.

## 1. Mappastruktúra

```
hangtoll/
├─ crates/
│  ├─ hangtoll-core/        UI- és Tauri-független mag                    [kész]
│  │  └─ src/
│  │     ├─ audio.rs        AudioClip, AudioSource trait, mikrofon (cpal)
│  │     ├─ resample.rs     folyamatos újramintavételezés 16 kHz-re
│  │     ├─ stt.rs          SttEngine trait + MockStt (tesztekhez)
│  │     ├─ correct.rs      kiejtés szerint leírt szavak javítása, tanulás a javításokból
│  │     ├─ names.rs        tulajdonnevek nagybetűvel, ragozva
│  │     ├─ phonetic.rs     magyar kiejtés, hangsorok távolsága
│  │     ├─ parakeet.rs     valódi felismerő, futásidőben betöltött könyvtárral
│  │     ├─ model.rs        motor és modell letöltése, SHA-256 ellenőrzéssel
│  │     ├─ format.rs       Formatter trait + szabályalapú formázó
│  │     ├─ pipeline.rs     állapotgép, szálak, események, TextSink trait
│  │     ├─ history.rs      előzmények (JSON-soronként) és órákra összesített statisztika
│  │     └─ settings.rs     verziózott JSON, profil / eszköz szétválasztva
│  ├─ hangtoll-cli/         a mag UI nélkül, hibakereséshez is            [kész]
│  ├─ hangtoll-link/        2. fázis: párosítás és helyi hálózati protokoll
│  └─ hangtoll-ffi/         2. fázis: UniFFI-kötés Kotlinhoz és Swifthez
├─ apps/
│  ├─ desktop/              Tauri v2 + React/TypeScript                   [kész]
│  │  ├─ src/               beállítások (React), pill (sima TS)
│  │  └─ src-tauri/         hotkey, tálca, beillesztés, ablakok
│  ├─ android/              2. fázis: Kotlin IME + gyorscsempe
│  └─ ios/                  2. fázis: Swift app + billentyűzet-bővítmény
└─ docs/
```

A függőség iránya mindig `apps → core`. A core három trait-en át beszél a külvilággal
(`AudioSource`, `SttEngine`, `TextSink`), és egyetlen esemény-callbacken jelez vissza.

## 2. Pipeline és szálak (1. fázis)

```
 hotkey / tálca / --toggle
        │ Start/Stop/Toggle/Cancel (csatorna, nem blokkol)
        ▼
 [vezérlőszál] ── nyitja és zárja a mikrofont
        │
 [audio callback] ─ mono f32 ─► lock-free gyűrű (2 s) ─► [ürítőszál]
   nem foglal, nem zárol                                  16 kHz + i16 + jelszint
        │ Stop
        ▼
 [feldolgozószál]  SttEngine ► Formatter ► TextSink
        │
        └─► Event { phase | level | result } ─► pill, beállításablak, CLI
```

- Az audio callback valós idejű, ezért ott nincs memóriafoglalás és zárolás.
- Az újramintavételezés felvétel közben fut, leállításkor már csak a maradék van hátra.
- A felvétel és a feldolgozás külön szálon van: az előző szöveg feldolgozása alatt
  már lehet újra diktálni.

### Késleltetési keret (gomb elengedésétől a szövegig)

| Szakasz | Keret | Megjegyzés |
|---|---|---|
| utolsó szótag bevárása | 100 ms | szándékos, különben levágja a szóvéget |
| maradék ürítése | < 30 ms | 15 ms-os ürítési ciklus |
| STT | a beszéd hosszának kb. fele | Intel N100-on mérve; ez dominál |
| szabályalapú formázás | < 1 ms | |
| Ollama (opcionális) | időkorláttal | túllépéskor a szabályalapú eredmény megy ki |
| beillesztés | mérendő | utána 250 ms várakozás a vágólap visszaállítása előtt |

Minden diktálás eredménye tartalmazza a mért időket (`sttMs`, `formatMs`, `totalMs`).

## 3. Memória (cél: 4 GB RAM-os gép)

- Hang: 16 kHz mono i16, azaz 1,9 MB/perc. A felvétel 10 percnél automatikusan lezárul,
  így legfeljebb ~19 MB.
- Az STT-modell az első használatkor töltődik be, és 2 perc tétlenség után kikerül a
  memóriából (`SttEngine::unload`).
- A beállításablak bezáráskor megsemmisül. A pill React nélküli, külön oldal.
- A felismerő futás közben kb. 0,8 GB-ot foglal (modell 355 MB, számítási puffer ~400 MB).
  Emellett egy helyi LLM már nem fér el kényelmesen 4 GB-on, ezért az Ollama ott alapból
  kikapcsolt lesz, vagy egy másik, helyi hálózati gépen fut.

### Modellválasztás (mérés: 10–12 magyar FLEURS-felvétel, Intel N100)

| Parakeet TDT v3 | Fájl | Szóhiba | |
|---|---|---|---|
| q4_0 | 356 MB | 19,6% (10 klip) | a 0.2-es változatig ezt használtuk |
| q4_k | 416 MB | 19,1% (ugyanaz a 10 klip) | nem érdemben jobb |
| q8_0 | 669 MB | 18,0% (12 klip; a q4_k ugyanitt 19,2%) | sokkal lassabb |

**A 0.3-as változattól a Parakeet Ultrát használjuk** (q4_k, 416 MB): a Moondream az NVIDIA modelljét tanította
tovább, a felépítés azonos. Mérés 67 FLEURS-felvételen (1223 szó), a saját szójavításunkkal együtt:

| Modell | Szóhiba | Hibátlan mondat | Átírás, medián (N100) |
|---|---|---|---|
| Parakeet v3, q4_0 | 17,7% | 12 | 4,2 mp |
| **Parakeet Ultra, q4_k** | **13,3%** | **20** | 4,1 mp |
| Whisper large-v3 (csak összevetésül, felhőben) | 12,3% | 19 | – |

A javulás párosított bootstrappal 2,6–6,4 százalékpont (95%). A q8_0 változat 4 GB memórián használhatatlanul lassú.

20 másodperc felett a felvételt szünetnél darabolva, már beszéd közben írjuk át. Ugyanazon a tíz
klipen: külön-külön 20,1%, összefűzve 20 mp-es darabokkal 25,8%, 10 mp-esekkel vagy egyben 28,9%.

A szóhiba szigorú: az eltérő számírás („tizenegyedik” / „11.”) és a félrehallott idegen név is
hibának számít.

## 4. Döntések

- **STT: Parakeet a whisper.cpp könyvtárával.** A hivatalos, előre fordított könyvtárat
  futásidőben töltjük be, ezért a fordításhoz nem kell CMake vagy LLVM. A verzió és az
  ellenőrzőösszeg rögzített, mert a `parakeet.rs` struktúrái az adott kiadáshoz igazodnak.
- **Beállítás: JSON, előzmény: soronként egy JSON.** Legfeljebb 5000 rövid szövegnél a felület a
  memóriában is azonnal keres, ezért az SQLite csak a fordítást és a telepítőt növelné. Új szövegnél a
  fájl végére írunk, módosításnál ideiglenes fájlon át cseréljük.
- **Statisztika külön fájlban, szöveg nélkül.** Óránkénti (UTC) összesítés, a helyi napokra a felület
  bontja. Így az előzmények törlése nem nullázza.
- **`profile` és `device` külön.** A `profile` (nyelv, formázás, szótár) szinkronizálható a
  telefonnal, a `device` (hotkey, mikrofon, beillesztési mód) sosem hagyja el a gépet.
- **Felhő:** nincs a kódban. Ha bekerül, alapból tiltott, és külön engedélyt kér.

## 5. 2. fázis: mobil

- **Android:** natív Kotlin IME (`InputMethodService`), mert a rendszerszintű beillesztésnek
  ez a támogatott útja. A core UniFFI-n át fut, a hangot az `AudioRecord` adja.
- **iOS:** a billentyűzet-bővítmény nem fér hozzá a mikrofonhoz, és szűk a memóriakerete.
  A felvétel ezért a fő appban történik, a billentyűzet csak beilleszti az eredményt.
- **Párosítás:** QR-kód a gépen (cím, port, egyszeri kulcs, tanúsítvány-ujjlenyomat), utána
  TLS a helyi hálózaton. A telefon 16 kHz-es hangot küld, a gép szöveget ad vissza. Alapból
  ki van kapcsolva, és kikapcsolva nem nyit portot.
- **Szinkron:** csak a `profile` objektum, verziószámmal.

## 6. Ismert platformkorlátok

- **Wayland:** az alkalmazások általában nem regisztrálhatnak globális gyorsbillentyűt és nem
  küldhetnek billentyűt más ablaknak. A gyorsbillentyűt a rendszerben a `vowelflow --toggle`
  parancsra kell kötni; ha a beillesztés nem megy, a „csak vágólap” mód marad.
- **Windows, rendszergazdai ablak:** normál jogú program nem tud bele billentyűt küldeni.
- **Vágólap:** a szöveg és a kép visszaállítható, más formátum (például másolt fájlok) nem.

## Másként ejtett szavak

A felismerő a ritka idegen szavakat gyakran hallás szerint írja le. A `correct.rs` a szót hangokra
bontja, és három helyen keresi: a felhasználó szótárában, a `data/kiejtes.txt` kiejtési szótárban,
végül (nem létező magyar szónál) a `data/szavak.txt` szólistában. A ragot a helyesírás szerint teszi
vissza. Létező, gyakori szóhoz csak akkor nyúl, ha a szabály vagy a szövegkörnyezet engedi.

Szóhiba javítás előtt és után:

| Minta | Előtte | Utána | Hibátlan mondat |
|---|---|---|---|
| Géphang, tiszta (a szabályok ezen készültek) | 12,0% | 1,7% | 23 → 36 / 40 |
| Három gyengébb géphang (ugyanazok a mondatok) | 21,5% | 14,7% | 44 → 63 / 120 |
| 40 új mondat, első mérés, változatlan szabályokkal | 18,6% | 15,6% | 16 → 18 / 40 |
| 22 új mondat, első mérés, változatlan szabályokkal | 20,7% | 17,4% | 6 → 9 / 22 |
| Emberi felolvasás (FLEURS, 76 klip) | 17,8% | 17,2% | 12 → 13 / 76 |

A maradék hiba túlnyomórészt akusztikus: ott a felismerő mást hallott, nem csak másként írta.
Újramérés: `hangtoll-cli words` kimenete a `hangtoll-cli correct` bemenete.

## Nagybetűk

A Levél és a Csevegés stílus minden mondatot nagybetűvel kezd; a rövidítések („pl.”) és a sorszámok pontja
nem zár mondatot. A Kód stílus ehhez nem nyúl. A tulajdonneveket a `names.rs` minden stílusban javítja. Név az a
szó, amely a helyesírási szótár szerint kisbetűvel helytelen: „budapesten” igen, „budapesti” nem. A köznévként is
létező vezetéknév („nagy”, „szabó”) csak keresztnév előtt név. A listákat a `tools/nevek.mjs` készíti.

Mérés 67 emberi felolvasáson (FLEURS, 1223 szó): a felismerő saját szövegében 14 kis- vagy nagybetűhiba volt, és
ennyi is maradt. Ha a bemenet csupa kisbetű, a hibák száma 113-ról 98-ra csökken (a mondatkezdések nélkül mérve).
Jól hallott köznév egyszer sem lett nagybetűs. A szóhiba nem változott (17,7%).
