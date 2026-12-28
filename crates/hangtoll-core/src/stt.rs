use crate::{audio::AudioClip, Result};

pub struct SttOptions<'a> {
    /// ISO 639-1 kód, vagy `None` az automatikus felismeréshez.
    pub language: Option<&'a str>,
}

/// Egy felismert szó, a hozzá tapadó írásjelekkel.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// Mennyire biztos benne a modell, 0 és 1 között.
    pub confidence: f32,
}

pub fn join(words: &[Word]) -> String {
    words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
}

/// Beszédfelismerő motor. A modellt az első `transcribe` hívásnál érdemes betölteni.
pub trait SttEngine: Send {
    fn transcribe(&mut self, clip: &AudioClip, options: &SttOptions) -> Result<Vec<Word>>;

    /// A felvétel indulásakor hívjuk, hogy a modell betöltődjön, amíg a felhasználó beszél.
    fn prepare(&mut self) {}

    /// Hosszabb tétlenség után hívjuk: itt kell elengedni a modell memóriáját.
    fn unload(&mut self) {}
}

/// Helyettesítő motor: nem ismer fel beszédet, csak igazolja, hogy a hang megérkezett.
#[derive(Default)]
pub struct MockStt;

impl SttEngine for MockStt {
    fn transcribe(&mut self, clip: &AudioClip, _: &SttOptions) -> Result<Vec<Word>> {
        let text = format!(
            "öö, ez egy próbaszöveg, a felvétel {:.1} másodperc volt, a csúcsszint {:.0}%",
            clip.duration_ms() as f32 / 1000.0,
            clip.peak() * 100.0
        );
        Ok(text.split(' ').map(|w| Word { text: w.into(), confidence: 1.0 }).collect())
    }
}
