#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod insert;

use hangtoll_core::audio::{input_devices, AudioSource, InputDevice, Microphone};
use hangtoll_core::format::RuleFormatter;
use hangtoll_core::history::{Entry, History, Hour, Stats};
use hangtoll_core::pipeline::{Dictator, Event, Parts, Phase, TextSink};
use hangtoll_core::settings::{DeviceSettings, DictionaryEntry, HotkeyMode, PillPosition, Settings, Theme};
use hangtoll_core::model::{ModelStore, DOWNLOAD_SIZE};
use hangtoll_core::parakeet::Parakeet;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::window::Color;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut, ShortcutState};

/// A mikrofonpróba magától is véget ér, hogy ne maradjon nyitva a mikrofon.
const MIC_TEST_MAX: Duration = Duration::from_secs(20);

struct AppState {
    settings: Arc<RwLock<Settings>>,
    path: PathBuf,
    dictator: Dictator,
    history: Mutex<History>,
    stats: Mutex<Stats>,
    /// Hamisra állítva a futó mikrofonpróba leáll.
    mic_test: Mutex<Arc<AtomicBool>>,
    /// Miért nem él a gyorsbillentyű vagy a mentett beállítás, ha nem él.
    startup_error: Mutex<Option<String>>,
    /// A lenyomva tartott billentyű ismétlései ellen.
    held: AtomicBool,
    /// A pill késleltetett elrejtése csak akkor fut le, ha közben nem történt semmi.
    pill_epoch: AtomicU64,
    store: ModelStore,
    /// Letöltött bájtok, ha éppen fut a telepítés.
    installing: Mutex<Option<u64>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    settings: Settings,
    /// A legújabb van elöl.
    history: Vec<Entry>,
    stats: Vec<Hour>,
    autostart: bool,
    version: String,
    startup_error: Option<String>,
    speech_ready: bool,
    speech_outdated: bool,
    installing: Option<u64>,
    download_size: u64,
}

#[tauri::command]
fn snapshot(app: AppHandle, state: State<AppState>) -> Snapshot {
    Snapshot {
        settings: state.settings.read().unwrap().clone(),
        history: state.history.lock().unwrap().entries().iter().rev().cloned().collect(),
        stats: state.stats.lock().unwrap().hours(),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        version: app.package_info().version.to_string(),
        startup_error: state.startup_error.lock().unwrap().clone(),
        speech_ready: state.store.installed(),
        speech_outdated: state.store.outdated(),
        installing: *state.installing.lock().unwrap(),
        download_size: DOWNLOAD_SIZE,
    }
}

#[tauri::command]
fn update_history(state: State<AppState>, id: u64, text: String, starred: bool) -> Result<(), String> {
    state.history.lock().unwrap().update(id, text, starred).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_history(state: State<AppState>, ids: Vec<u64>) -> Result<(), String> {
    state.history.lock().unwrap().remove(&ids).map_err(|e| e.to_string())
}

#[tauri::command]
fn clear_history(state: State<AppState>) -> Result<(), String> {
    state.history.lock().unwrap().clear().map_err(|e| e.to_string())
}

#[tauri::command]
fn clear_stats(state: State<AppState>) -> Result<(), String> {
    state.stats.lock().unwrap().clear().map_err(|e| e.to_string())
}

/// A Letöltések mappába ment, meglévő fájlt sosem ír felül. A helyi dátumokat a felület
/// írja bele, ezért a kész tartalmat kapja meg.
#[tauri::command]
fn export_history(app: AppHandle, format: String, content: String) -> Result<String, String> {
    if !["txt", "md", "csv"].contains(&format.as_str()) {
        return Err("Ismeretlen fájlformátum".into());
    }
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    for n in 1..1000 {
        let suffix = if n == 1 { String::new() } else { format!("-{n}") };
        let path = dir.join(format!("vowelflow-elozmenyek{suffix}.{format}"));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                return std::io::Write::write_all(&mut file, content.as_bytes())
                    .map(|_| path.display().to_string())
                    .map_err(|e| format!("Az exportálás nem sikerült: {e}"));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("Az exportálás nem sikerült: {e}")),
        }
    }
    Err("Túl sok korábbi export van a Letöltések mappában".into())
}

#[tauri::command]
fn set_autostart(app: AppHandle, on: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    if on { launcher.enable() } else { launcher.disable() }.map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_dictation(state: State<AppState>) {
    state.dictator.cancel();
}

/// Csak a jelszintet küldi a felületnek, a hangot eldobja.
#[tauri::command]
fn mic_test(app: AppHandle, state: State<AppState>, on: bool) {
    let mut current = state.mic_test.lock().unwrap();
    current.store(false, SeqCst);
    if !on {
        return;
    }
    let running = Arc::new(AtomicBool::new(true));
    *current = running.clone();
    let device = state.settings.read().unwrap().device.input_device.clone();
    std::thread::spawn(move || {
        let levels = app.clone();
        let level = Arc::new(move |value: f32| {
            let _ = levels.emit("mic-level", value);
        });
        let error = match Microphone.start(device.as_deref(), level) {
            Ok(capture) => {
                let start = Instant::now();
                while running.load(SeqCst)
                    && !capture.ended()
                    && start.elapsed() < MIC_TEST_MAX
                    && app.get_webview_window("settings").is_some()
                {
                    std::thread::sleep(Duration::from_millis(50));
                }
                drop(capture.finish());
                None
            }
            Err(e) => Some(e.to_string()),
        };
        // Ha közben új próba indult, annak a végét majd az jelzi.
        if running.swap(false, SeqCst) || error.is_some() {
            let _ = app.emit("mic-test-end", error);
        }
    });
}

/// Letölti a beszédfelismerőt. Csak a felhasználó gombnyomására indul.
#[tauri::command]
async fn install_speech(app: AppHandle) -> Result<(), String> {
    let store = {
        let state = app.state::<AppState>();
        let mut installing = state.installing.lock().unwrap();
        if installing.is_some() {
            return Err("A letöltés már folyamatban van".into());
        }
        *installing = Some(0);
        state.store.clone()
    };
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let progress = |done: u64| {
            *handle.state::<AppState>().installing.lock().unwrap() = Some(done);
            let _ = handle.emit("install", done);
        };
        store.install(&progress, &AtomicBool::new(false)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string());
    *app.state::<AppState>().installing.lock().unwrap() = None;
    result?
}

#[tauri::command]
fn toggle_dictation(app: AppHandle) {
    toggle(&app);
}

/// A kijavított szövegből megtanulható szavak. A szótárba a felület menti, a többi beállítással együtt.
#[tauri::command]
fn learn(before: String, after: String) -> Vec<DictionaryEntry> {
    hangtoll_core::correct::learn(&before, &after)
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    insert::copy(&text)
}

/// Felismerő nélkül nem indítunk felvételt, hanem megmutatjuk, mi a teendő.
fn can_record(app: &AppHandle) -> bool {
    let ready = app.state::<AppState>().store.installed();
    if !ready {
        let message = Some("Előbb töltsd le a beszédfelismerőt".into());
        on_event(app, Event::Phase { phase: Phase::Error, message });
        show_settings(app);
    }
    ready
}

fn toggle(app: &AppHandle) {
    if can_record(app) {
        app.state::<AppState>().dictator.toggle();
    }
}

/// `async`, hogy az eszközök felsorolása ne a UI-szálat fogja.
#[tauri::command]
async fn list_devices() -> Result<Vec<InputDevice>, String> {
    input_devices().map_err(|e| e.to_string())
}

#[tauri::command]
fn save_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> Result<(), String> {
    let old = state.settings.read().unwrap().device.clone();
    let hotkeys = |d: &DeviceSettings| (d.hotkey.clone(), d.repaste_hotkey.clone());
    // A gyorsbillentyűhöz csak akkor nyúlunk, ha tényleg változott, vagy korábban nem élt.
    let touch = hotkeys(&old) != hotkeys(&settings.device) || state.startup_error.lock().unwrap().is_some();
    let restore = |e: String| {
        if touch {
            let _ = register_hotkeys(&app, &old);
        }
        e
    };
    if touch {
        register_hotkeys(&app, &settings.device).map_err(restore)?;
    }
    settings.save(&state.path).map_err(|e| restore(e.to_string()))?;
    let keep_days = settings.device.keep_days;
    *state.settings.write().unwrap() = settings;
    if keep_days != old.keep_days {
        state.history.lock().unwrap().prune(keep_days, now_ms()).map_err(|e| e.to_string())?;
    }
    *state.startup_error.lock().unwrap() = None;
    Ok(())
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn parse_hotkey(hotkey: &str) -> Result<Shortcut, String> {
    hotkey.parse().map_err(|e| format!("Érvénytelen gyorsbillentyű ({hotkey}): {e}"))
}

fn register_hotkeys(app: &AppHandle, device: &DeviceSettings) -> Result<(), String> {
    let mut wanted = vec![(&device.hotkey, parse_hotkey(&device.hotkey)?)];
    if let Some(repaste) = &device.repaste_hotkey {
        let shortcut = parse_hotkey(repaste)?;
        if shortcut == wanted[0].1 {
            return Err("Ez a gyorsbillentyű már a diktálásé, válassz másikat".into());
        }
        wanted.push((repaste, shortcut));
    }
    let shortcuts = app.global_shortcut();
    shortcuts.unregister_all().map_err(|e| e.to_string())?;
    for (name, shortcut) in wanted {
        shortcuts.register(shortcut).map_err(|e| {
            format!("A(z) {name} nem foglalható le, lehet, hogy más program használja ({e})")
        })?;
    }
    Ok(())
}

/// Az Esc csak felvétel közben a miénk, máskor minden program a szokásos módon kapja meg.
fn hold_escape(app: &AppHandle, hold: bool) {
    let escape = Shortcut::new(None, Code::Escape);
    let shortcuts = app.global_shortcut();
    match (hold, shortcuts.is_registered(escape)) {
        (true, false) => {
            let _ = shortcuts.register(escape);
        }
        (false, true) => {
            let _ = shortcuts.unregister(escape);
        }
        _ => {}
    }
}

/// Újra beilleszti az utolsó szöveget, például ha elsőre rossz ablakba került.
fn repaste(app: &AppHandle) {
    let state = app.state::<AppState>();
    let last = state.history.lock().unwrap().entries().last().map(|e| e.text.clone());
    let settings = state.settings.read().unwrap().clone();
    let app = app.clone();
    std::thread::spawn(move || {
        let result = match last {
            Some(text) => insert::ActiveWindow::default().deliver(&text, &settings),
            None => Err("Még nincs mit beilleszteni".into()),
        };
        if let Err(message) = result {
            on_event(&app, Event::Phase { phase: Phase::Error, message: Some(message) });
        }
    });
}

fn on_hotkey(app: &AppHandle, shortcut: &Shortcut, key: ShortcutState) {
    let state = app.state::<AppState>();
    if *shortcut == Shortcut::new(None, Code::Escape) {
        if key == ShortcutState::Pressed {
            state.dictator.cancel();
        }
        return;
    }
    let (mode, is_repaste) = {
        let settings = state.settings.read().unwrap();
        let device = &settings.device;
        let repaste = device.repaste_hotkey.as_deref().and_then(|h| parse_hotkey(h).ok());
        (device.hotkey_mode, repaste.as_ref() == Some(shortcut))
    };
    if is_repaste {
        if key == ShortcutState::Pressed {
            repaste(app);
        }
        return;
    }
    match key {
        ShortcutState::Pressed if state.held.swap(true, SeqCst) => {}
        ShortcutState::Pressed if !can_record(app) => {}
        ShortcutState::Pressed => match mode {
            HotkeyMode::PushToTalk => state.dictator.start(),
            HotkeyMode::Toggle => state.dictator.toggle(),
        },
        ShortcutState::Released => {
            state.held.store(false, SeqCst);
            if mode == HotkeyMode::PushToTalk {
                state.dictator.stop();
            }
        }
    }
}

fn on_event(app: &AppHandle, event: Event) {
    match &event {
        Event::Level { .. } => {
            // A jelszint nem állapotváltás: a pill láthatóságához nem nyúl.
        }
        Event::Phase { phase, .. } => {
            show_pill(app, *phase);
            let (escape, sounds) = {
                let state = app.state::<AppState>();
                let settings = state.settings.read().unwrap();
                (settings.device.esc_cancels, settings.device.sounds)
            };
            hold_escape(app, escape && *phase == Phase::Recording);
            if sounds {
                let _ = app.emit_to("pill", "cue", phase);
            }
        }
        Event::Result { dictation } => {
            let state = app.state::<AppState>();
            let temporary = !state.settings.read().unwrap().device.save_history;
            let (entry, saved) = state.history.lock().unwrap().add(Entry {
                at: now_ms(),
                text: dictation.text.clone(),
                audio_ms: dictation.audio_ms,
                total_ms: dictation.total_ms,
                temporary,
                ..Default::default()
            });
            let saved = saved.and(state.stats.lock().unwrap().add(&entry));
            let _ = app.emit("history", &entry);
            if let Err(e) = saved {
                let _ = app.emit("notice", e.to_string());
            }
        }
    }
    let _ = app.emit("dictation", &event);
}

fn show_pill(app: &AppHandle, phase: Phase) {
    let state = app.state::<AppState>();
    let epoch = state.pill_epoch.fetch_add(1, SeqCst) + 1;
    let Some(pill) = app.get_webview_window("pill") else { return };
    let hide_after = match phase {
        Phase::Idle => {
            let _ = pill.hide();
            return;
        }
        Phase::Done => Some(Duration::from_millis(900)),
        Phase::Error => Some(Duration::from_secs(4)),
        _ => None,
    };
    // Új felvételkor vagy rejtett állapotból mindig az aktuális kijelzőre kerül.
    if phase == Phase::Recording || !pill.is_visible().unwrap_or(false) {
        let position = state.settings.read().unwrap().device.pill_position;
        place_pill(&pill, position);
    }
    let _ = pill.show();
    if let Some(delay) = hide_after {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(delay);
            if app.state::<AppState>().pill_epoch.load(SeqCst) == epoch {
                let _ = pill.hide();
            }
        });
    }
}

/// Alulra vagy felülre, középre, arra a kijelzőre, amelyiken az egérmutató van.
fn place_pill(pill: &tauri::WebviewWindow, position: PillPosition) {
    let monitor = pill
        .cursor_position()
        .ok()
        .and_then(|p| pill.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| pill.primary_monitor().ok().flatten());
    if let (Some(monitor), Ok(size)) = (monitor, pill.outer_size()) {
        let area = monitor.work_area();
        let margin = (24.0 * monitor.scale_factor()) as i32;
        let _ = pill.set_position(PhysicalPosition::new(
            area.position.x + (area.size.width as i32 - size.width as i32) / 2,
            match position {
                PillPosition::Top => area.position.y + margin,
                PillPosition::Bottom => {
                    area.position.y + area.size.height as i32 - size.height as i32 - margin
                }
            },
        ));
    }
}

/// Az ablak igény szerint jön létre és bezáráskor megszűnik, hogy ne foglaljon memóriát.
/// Külön szálon, mert Windowson eseménykezelőből létrehozva holtpontra futhat.
fn show_settings(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(window) = app.get_webview_window("settings") {
            let _ = window.unminimize();
            let _ = window.set_focus();
            return;
        }
        // Az ablak alapszíne a felületével egyezik, hogy megnyitáskor ne villanjon.
        let theme = app.state::<AppState>().settings.read().unwrap().device.theme;
        let light = theme == Theme::Light
            || theme == Theme::System
                && app.get_webview_window("pill").and_then(|w| w.theme().ok()) == Some(tauri::Theme::Light);
        let background = if light { Color(255, 246, 241, 255) } else { Color(26, 18, 32, 255) };
        let built = WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("index.html".into()))
            .title("Vowelflow")
            .inner_size(960.0, 700.0)
            .min_inner_size(420.0, 480.0)
            .background_color(background)
            .build();
        if let Err(e) = built {
            eprintln!("A beállításablak nem nyílt meg: {e}");
        }
    });
}

/// Parancssori vezérlés, például Wayland alatt a rendszer gyorsbillentyűjéhez.
fn handle_args(app: &AppHandle, args: &[String]) {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has("--toggle") {
        toggle(app);
    } else if has("--cancel") {
        app.state::<AppState>().dictator.cancel();
    } else if !has("--hidden") {
        show_settings(app);
    }
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let path = app.path().app_config_dir()?.join("settings.json");
    let (settings, load_error) = match Settings::load(&path) {
        Ok(s) => (s, None),
        Err(e) => (Settings::default(), Some(e.to_string())),
    };
    let device = settings.device.clone();
    let mut load_error = load_error;
    let data = app.path().app_config_dir()?;
    let history_path = data.join("history.jsonl");
    let mut history = History::load(history_path.clone()).or_else(|e| {
        // Olvashatatlan fájlnál félretesszük, és üres előzménnyel indulunk.
        load_error.get_or_insert(e.to_string());
        let _ = std::fs::rename(&history_path, history_path.with_extension("jsonl.bad"));
        History::load(history_path.clone())
    })?;
    if let Err(e) = history.prune(device.keep_days, now_ms()) {
        load_error.get_or_insert(e.to_string());
    }
    let settings = Arc::new(RwLock::new(settings));

    let store = ModelStore::new(app.path().app_local_data_dir()?.join("speech"));
    let events = handle.clone();
    let dictator = Dictator::spawn(Parts {
        source: Box::new(Microphone),
        stt: Box::new(Parakeet::new(store.clone())),
        formatter: Box::new(RuleFormatter),
        sink: Box::new(insert::ActiveWindow::default()),
        settings: settings.clone(),
        on_event: Arc::new(move |e| on_event(&events, e)),
    });
    app.manage(AppState {
        settings,
        path,
        dictator,
        history: Mutex::new(history),
        stats: Mutex::new(Stats::load(data.join("stats.json"))),
        mic_test: Default::default(),
        startup_error: Mutex::new(load_error),
        held: Default::default(),
        pill_epoch: Default::default(),
        store,
        installing: Default::default(),
    });

    if let Err(e) = register_hotkeys(&handle, &device) {
        app.state::<AppState>().startup_error.lock().unwrap().get_or_insert(e);
    }
    if let Some(pill) = app.get_webview_window("pill") {
        let _ = pill.set_ignore_cursor_events(true);
    }

    let open = MenuItem::with_id(app, "open", "Vowelflow megnyitása", true, None::<&str>)?;
    let record = MenuItem::with_id(app, "toggle", "Diktálás indítása / leállítása", true, None::<&str>)?;
    let copy_last = MenuItem::with_id(app, "copy", "Utolsó szöveg másolása", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Kilépés", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::new()
        .tooltip("Vowelflow")
        .menu(&Menu::with_items(app, &[&open, &record, &copy_last, &quit])?)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_settings(app),
            "toggle" => toggle(app),
            "copy" => {
                let state = app.state::<AppState>();
                let last = state.history.lock().unwrap().entries().last().map(|e| e.text.clone());
                if let Some(text) = last {
                    let _ = insert::copy(&text);
                }
            }
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;

    handle_args(&handle, &std::env::args().skip(1).collect::<Vec<_>>());
    Ok(())
}

fn main() {
    tauri::Builder::default()
        // Elsőként kell regisztrálni, hogy a második példány semmit se indítson el.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            handle_args(app, args.get(1..).unwrap_or_default())
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| on_hotkey(app, shortcut, event.state()))
                .build(),
        )
        .plugin(tauri_plugin_autostart::Builder::new().args(["--hidden"]).build())
        .invoke_handler(tauri::generate_handler![
            snapshot,
            list_devices,
            save_settings,
            install_speech,
            toggle_dictation,
            cancel_dictation,
            update_history,
            delete_history,
            clear_history,
            clear_stats,
            export_history,
            set_autostart,
            mic_test,
            copy_text,
            learn
        ])
        .setup(setup)
        .run(tauri::generate_context!())
        .expect("a Vowelflow nem tudott elindulni");
}
