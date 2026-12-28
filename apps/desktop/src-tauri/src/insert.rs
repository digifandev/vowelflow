//! Szöveg beillesztése az éppen aktív ablakba.

use arboard::{Clipboard, ImageData};
use enigo::{Direction, Enigo, Key, Keyboard};
use hangtoll_core::pipeline::TextSink;
use hangtoll_core::settings::{InsertMode, Settings};
use std::thread::sleep;
use std::time::Duration;

/// Ennyi időt kap a célalkalmazás, hogy kiolvassa a vágólapot a visszaállítás előtt.
const PASTE_SETTLE: Duration = Duration::from_millis(250);

/// A `Clipboard` végig él: X11-en a másolt tartalom a tulajdonossal együtt tűnne el.
#[derive(Default)]
pub struct ActiveWindow {
    clipboard: Option<Clipboard>,
}

enum Saved {
    Text(String),
    Image(ImageData<'static>),
    /// Üres, vagy olyan formátum, amelyet nem tudunk visszaírni.
    Nothing,
}

impl TextSink for ActiveWindow {
    fn deliver(&mut self, text: &str, settings: &Settings) -> Result<(), String> {
        match settings.device.insert_mode {
            InsertMode::Clipboard => {
                self.clipboard()?.set_text(text).map_err(|e| clipboard_error(e))
            }
            InsertMode::Type => {
                wait_for_modifiers()?;
                keyboard()?.text(text).map_err(|e| format!("Nem sikerült begépelni: {e}"))
            }
            InsertMode::Paste => self.paste(text),
        }
    }
}

impl ActiveWindow {
    fn clipboard(&mut self) -> Result<&mut Clipboard, String> {
        if self.clipboard.is_none() {
            self.clipboard = Some(Clipboard::new().map_err(|e| clipboard_error(e))?);
        }
        Ok(self.clipboard.as_mut().unwrap())
    }

    fn paste(&mut self, text: &str) -> Result<(), String> {
        let clipboard = self.clipboard()?;
        let saved = if let Ok(t) = clipboard.get_text() {
            Saved::Text(t)
        } else if let Ok(i) = clipboard.get_image() {
            Saved::Image(i)
        } else {
            Saved::Nothing
        };
        set_transient(clipboard, text).map_err(|e| clipboard_error(e))?;

        // Hiba esetén nem állítjuk vissza a vágólapot, így a szöveg kézzel beilleszthető.
        wait_for_modifiers()
            .and_then(|_| send_paste())
            .map_err(|e| format!("{e} – a szöveg a vágólapon van"))?;

        sleep(PASTE_SETTLE);
        // Csak akkor nyúlunk hozzá, ha közben más nem másolt rá.
        if clipboard.get_text().is_ok_and(|t| t.replace("\r\n", "\n") == text.replace("\r\n", "\n")) {
            let _ = match saved {
                Saved::Text(t) => clipboard.set_text(t),
                Saved::Image(i) => clipboard.set_image(i),
                Saved::Nothing => Ok(()),
            };
        }
        Ok(())
    }
}

fn clipboard_error(e: arboard::Error) -> String {
    match e {
        arboard::Error::ClipboardOccupied => "A vágólapot épp más program használja, próbáld újra".into(),
        e => format!("Vágólaphiba: {e}"),
    }
}

/// Másolás a beállításablak gombjáról. X11-en a másolat tulajdonosának élnie kell, ezért
/// ott a háttérben várunk, amíg más át nem veszi a vágólapot.
pub fn copy(text: &str) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(|e| clipboard_error(e))?;
    #[cfg(target_os = "linux")]
    {
        use arboard::SetExtLinux;
        let text = text.to_owned();
        std::thread::spawn(move || clipboard.set().wait().text(text));
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    clipboard.set_text(text).map_err(|e| clipboard_error(e))
}

/// Az átmeneti másolat Windowson nem kerül a vágólapelőzménybe és a felhőbe.
fn set_transient(clipboard: &mut Clipboard, text: &str) -> Result<(), arboard::Error> {
    #[cfg(windows)]
    {
        use arboard::SetExtWindows;
        clipboard.set().exclude_from_history().exclude_from_cloud().text(text)
    }
    #[cfg(not(windows))]
    clipboard.set_text(text)
}

fn keyboard() -> Result<Enigo, String> {
    Enigo::new(&enigo::Settings::default())
        .map_err(|e| format!("Nem lehet billentyűt küldeni: {e}"))
}

fn send_paste() -> Result<(), String> {
    #[cfg(windows)]
    let v = Key::V;
    #[cfg(not(windows))]
    let v = Key::Unicode('v');
    let mut enigo = keyboard()?;
    let pressed = enigo
        .key(Key::Control, Direction::Press)
        .and_then(|_| enigo.key(v, Direction::Click));
    let released = enigo.key(Key::Control, Direction::Release);
    pressed.and(released).map_err(|e| format!("Nem sikerült beilleszteni: {e}"))
}

/// Megvárja, amíg a gyorsbillentyű módosítóit elengedik, különben a Ctrl+V-ből
/// például Ctrl+Shift+V lenne.
#[cfg(windows)]
fn wait_for_modifiers() -> Result<(), String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    for _ in 0..200 {
        let held = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
            .iter()
            .any(|k| unsafe { GetAsyncKeyState(*k as i32) } < 0);
        if !held {
            return Ok(());
        }
        sleep(Duration::from_millis(10));
    }
    Err("Lenyomva maradt egy módosító billentyű".into())
}

/// X11/Wayland alatt nincs egységes lekérdezés, ezért felengedjük a módosítókat.
#[cfg(not(windows))]
fn wait_for_modifiers() -> Result<(), String> {
    let mut enigo = keyboard()?;
    for key in [Key::Shift, Key::Control, Key::Alt, Key::Meta] {
        enigo.key(key, Direction::Release).map_err(|e| e.to_string())?;
    }
    sleep(Duration::from_millis(20));
    Ok(())
}
