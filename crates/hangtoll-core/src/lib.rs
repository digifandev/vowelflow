//! A Vowelflow magja: hangrögzítés, beszédfelismerés, formázás és beállítások.
//! Nem tud a felhasználói felületről; asztali app, CLI és mobil kliens is ráköthető.

pub mod audio;
pub mod correct;
pub mod format;
pub mod history;
#[cfg(feature = "parakeet")]
pub mod model;
mod names;
#[cfg(feature = "parakeet")]
pub mod parakeet;
mod phonetic;
pub mod pipeline;
pub mod resample;
pub mod settings;
pub mod stt;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Letöltési hiba: {0}")]
    Model(String),
    #[error("Mikrofonhiba: {0}")]
    Audio(String),
    #[error("Átírási hiba: {0}")]
    Stt(String),
    #[error("Formázási hiba: {0}")]
    Format(String),
    #[error("Beállításhiba: {0}")]
    Settings(String),
    #[error("Az előzmények mentése nem sikerült: {0}")]
    History(String),
}

pub type Result<T> = std::result::Result<T, Error>;
