#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod insert;

use hangtoll_core::audio::{input_devices, InputDevice, Microphone};
use hangtoll_core::format::RuleFormatter;
use hangtoll_core::pipeline::{Dictation, Dictator, Event, Parts, Phase};
use hangtoll_core::settings::{DictionaryEntry, HotkeyMode, Settings};
use hangtoll_core::model::{ModelStore, DOWNLOAD_SIZE};
use hangtoll_core::parakeet::Parakeet;
use serde::Serialize;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// Az utolsó diktálások csak a memóriában élnek; a tartós előzmény külön lépés.
const RECENT: usize = 20;

struct AppState {
    settings: Arc<RwLock<Settings>>,
    path: PathBuf,
    dictator: Dictator,
    recent: Mutex<VecDeque<Dictation>>,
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
    recent: Vec<Dictation>,
    startup_error: Option<String>,
    speech_ready: bool,
    installing: Option<u64>,
    download_size: u64,
}

#[tauri::command]
fn snapshot(state: State<AppState>) -> Snapshot {
    Snapshot {
        settings: state.settings.read().unwrap().clone(),
        recent: state.recent.lock().unwrap().iter().cloned().collect(),
        startup_error: state.startup_error.lock().unwrap().clone(),
        speech_ready: state.store.installed(),
        installing: *state.installing.lock().unwrap(),
        download_size: DOWNLOAD_SIZE,
    }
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
    let old = state.settings.read().unwrap().device.hotkey.clone();
    let restore = |e: String| {
        let _ = register_hotkey(&app, &old);
        e
    };
    register_hotkey(&app, &settings.device.hotkey).map_err(restore)?;
    settings.save(&state.path).map_err(|e| restore(e.to_string()))?;
    *state.settings.write().unwrap() = settings;
    *state.startup_error.lock().unwrap() = None;
    Ok(())
}

fn register_hotkey(app: &AppHandle, hotkey: &str) -> Result<(), String> {
    let shortcut: Shortcut =
        hotkey.parse().map_err(|e| format!("Érvénytelen gyorsbillentyű ({hotkey}): {e}"))?;
    let shortcuts = app.global_shortcut();
    shortcuts.unregister_all().map_err(|e| e.to_string())?;
    shortcuts
        .register(shortcut)
        .map_err(|e| format!("A(z) {hotkey} nem foglalható le, lehet, hogy más program használja ({e})"))
}

fn on_hotkey(app: &AppHandle, key: ShortcutState) {
    let state = app.state::<AppState>();
    let mode = state.settings.read().unwrap().device.hotkey_mode;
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
        Event::Phase { phase, .. } => show_pill(app, *phase),
        Event::Result { dictation } => {
            let state = app.state::<AppState>();
            let mut recent = state.recent.lock().unwrap();
            recent.push_front(dictation.clone());
            recent.truncate(RECENT);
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
        place_pill(&pill);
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

/// Alulra, középre, arra a kijelzőre, amelyiken az egérmutató van.
fn place_pill(pill: &tauri::WebviewWindow) {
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
            area.position.y + area.size.height as i32 - size.height as i32 - margin,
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
        let built = WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("index.html".into()))
            .title("Vowelflow")
            .inner_size(520.0, 720.0)
            .min_inner_size(420.0, 480.0)
            .background_color(tauri::window::Color(24, 21, 30, 255))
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
    let hotkey = settings.device.hotkey.clone();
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
        recent: Default::default(),
        startup_error: Mutex::new(load_error),
        held: Default::default(),
        pill_epoch: Default::default(),
        store,
        installing: Default::default(),
    });

    if let Err(e) = register_hotkey(&handle, &hotkey) {
        app.state::<AppState>().startup_error.lock().unwrap().get_or_insert(e);
    }
    if let Some(pill) = app.get_webview_window("pill") {
        let _ = pill.set_ignore_cursor_events(true);
    }

    let open = MenuItem::with_id(app, "open", "Beállítások", true, None::<&str>)?;
    let record = MenuItem::with_id(app, "toggle", "Diktálás indítása / leállítása", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Kilépés", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::new()
        .tooltip("Vowelflow")
        .menu(&Menu::with_items(app, &[&open, &record, &quit])?)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_settings(app),
            "toggle" => toggle(app),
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
                .with_handler(|app, _shortcut, event| on_hotkey(app, event.state()))
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            snapshot,
            list_devices,
            save_settings,
            install_speech,
            toggle_dictation,
            copy_text,
            learn
        ])
        .setup(setup)
        .run(tauri::generate_context!())
        .expect("a Vowelflow nem tudott elindulni");
}
