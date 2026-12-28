use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const SETTINGS_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub version: u32,
    pub profile: Profile,
    pub device: DeviceSettings,
}

/// Eszközök között megosztható rész (2. fázis: szinkron a telefonnal).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    /// ISO 639-1 kód, vagy `null` az automatikus felismeréshez.
    pub language: Option<String>,
    pub format: FormatSettings,
    pub dictionary: Vec<DictionaryEntry>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FormatSettings {
    pub enabled: bool,
    pub mode: FormatMode,
    pub remove_fillers: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FormatMode {
    /// Nagy kezdőbetű, mondatzáró pont.
    #[default]
    Document,
    /// Ahogy elhangzott, záró pont nélkül.
    Chat,
    /// Nem nyúl a kis- és nagybetűkhöz és az írásjelekhez.
    Code,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DictionaryEntry {
    pub from: String,
    pub to: String,
}

/// Csak erre a gépre vonatkozó beállítások; sosem szinkronizálódnak.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DeviceSettings {
    pub hotkey: String,
    pub hotkey_mode: HotkeyMode,
    /// Mikrofon azonosítója, vagy `null` a rendszer alapértelmezettjéhez.
    pub input_device: Option<String>,
    pub insert_mode: InsertMode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HotkeyMode {
    #[default]
    PushToTalk,
    Toggle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InsertMode {
    /// Vágólap + Ctrl+V, utána az eredeti vágólap visszaáll.
    #[default]
    Paste,
    /// Karakterenkénti gépelés, a vágólap érintése nélkül.
    Type,
    /// Csak vágólapra másol.
    Clipboard,
}

impl Default for Settings {
    fn default() -> Self {
        Self { version: SETTINGS_VERSION, profile: Default::default(), device: Default::default() }
    }
}

impl Default for FormatSettings {
    fn default() -> Self {
        Self { enabled: true, mode: Default::default(), remove_fillers: true }
    }
}

impl Default for DeviceSettings {
    fn default() -> Self {
        Self {
            hotkey: "Ctrl+Shift+Space".into(),
            hotkey_mode: Default::default(),
            input_device: None,
            insert_mode: Default::default(),
        }
    }
}

impl Settings {
    /// Hiányzó fájlnál az alapértékeket adja. Az olvashatatlan fájlt félreteszi
    /// `settings.json.bad` néven, hogy a felhasználó szótára ne vesszen el.
    pub fn load(path: &Path) -> Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(Error::Settings(e.to_string())),
        };
        match serde_json::from_str(&text) {
            Ok(settings) => Ok(settings),
            Err(_) => {
                std::fs::rename(path, path.with_extension("json.bad"))
                    .map_err(|e| Error::Settings(e.to_string()))?;
                Ok(Self::default())
            }
        }
    }

    /// Ideiglenes fájlon át ment, így áramszünet sem hagy félkész beállítást.
    pub fn save(&self, path: &Path) -> Result<()> {
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = path.with_extension("json.tmp");
            let mut file = std::fs::File::create(&tmp)?;
            std::io::Write::write_all(&mut file, &serde_json::to_vec_pretty(self)?)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&tmp, path)
        };
        write().map_err(|e| Error::Settings(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("uj/settings.json");
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
        let mut s = Settings::default();
        s.device.hotkey_mode = HotkeyMode::Toggle;
        s.profile.dictionary.push(DictionaryEntry { from: "tauri".into(), to: "Tauri".into() });
        s.save(&path).unwrap();
        s.save(&path).unwrap(); // meglévő fájl felülírása
        assert_eq!(Settings::load(&path).unwrap(), s);
    }

    #[test]
    fn partial_file_gets_defaults_and_bad_file_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, r#"{"device":{"hotkey":"F9"},"ismeretlen":1}"#).unwrap();
        let s = Settings::load(&path).unwrap();
        assert_eq!(s.device.hotkey, "F9");
        assert!(s.profile.format.enabled);

        std::fs::write(&path, "{ hibás").unwrap();
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
        assert_eq!(std::fs::read_to_string(dir.path().join("settings.json.bad")).unwrap(), "{ hibás");
    }
}
