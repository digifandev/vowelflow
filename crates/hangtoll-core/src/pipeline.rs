//! Állapotgép: vezérlőszál (mikrofon) + feldolgozószál (STT → formázás → kézbesítés).

use crate::audio::{ActiveCapture, AudioClip, AudioSource, LevelFn};
use crate::correct::Corrector;
use crate::format::Formatter;
use crate::settings::Settings;
use crate::stt::{join, SttEngine, SttOptions, Word};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

/// Ennél rövidebb felvétel véletlen gombnyomás.
const MIN_CLIP_MS: u64 = 300;
/// Ez alatt a csúcsszint alatt némának tekintjük a mikrofont.
const SILENCE_PEAK: f32 = 0.003;
/// Ennél halkabb jelszint (RMS) biztosan nem beszéd.
const SPEECH_LEVEL: f32 = 0.004;
/// Ennyi tétlenség után engedjük el a modell memóriáját.
const UNLOAD_AFTER: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Idle,
    Recording,
    Transcribing,
    Formatting,
    Done,
    Error,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    Phase { phase: Phase, message: Option<String> },
    Level { value: f32 },
    Result { dictation: Dictation },
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dictation {
    pub raw: String,
    pub text: String,
    pub audio_ms: u64,
    pub stt_ms: u64,
    pub format_ms: u64,
    /// A leállítástól a kész szövegig eltelt idő, kézbesítés nélkül.
    pub total_ms: u64,
}

/// Ahová a kész szöveg kerül: aktív ablak, vágólap, stdout, IME.
pub trait TextSink: Send {
    fn deliver(&mut self, text: &str, settings: &Settings) -> std::result::Result<(), String>;
}

pub struct Parts {
    pub source: Box<dyn AudioSource>,
    pub stt: Box<dyn SttEngine>,
    pub formatter: Box<dyn Formatter>,
    pub sink: Box<dyn TextSink>,
    pub settings: Arc<RwLock<Settings>>,
    pub on_event: Arc<dyn Fn(Event) + Send + Sync>,
}

enum Cmd {
    Start,
    Stop,
    Toggle,
    Cancel,
}

enum Job {
    /// Elindult egy felvétel: a modell már töltődhet.
    Prepare,
    /// Egy lezárt rész, miközben a felvétel még tart.
    Part(AudioClip),
    /// A felvétel vége: a maradék hang, ezután jön a formázás és a kézbesítés.
    Last { clip: AudioClip, stopped: Instant },
    /// Megszakított felvétel: az eddigi részek eldobása.
    Discard,
}

/// Egy felvétel eddig átírt részei.
#[derive(Default)]
struct Draft {
    words: Vec<Word>,
    audio_ms: u64,
    stt_ms: u64,
}

fn has_speech(clip: &AudioClip) -> bool {
    clip.duration_ms() >= MIN_CLIP_MS && clip.peak() >= SILENCE_PEAK
}

/// Távirányító a pipeline-hoz. Egyik hívás sem blokkol, UI-szálról is biztonságos.
#[derive(Clone)]
pub struct Dictator {
    tx: Sender<Cmd>,
}

impl Dictator {
    pub fn spawn(parts: Parts) -> Self {
        let Parts { source, stt, formatter, sink, settings, on_event } = parts;
        let recording = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let (job_tx, job_rx) = channel();
        let control = Control {
            source,
            settings: settings.clone(),
            emit: on_event.clone(),
            recording: recording.clone(),
            jobs: job_tx,
            parts_sent: false,
            quiet: Default::default(),
        };
        let worker = Worker { stt, formatter, sink, settings, emit: on_event, recording, draft: Draft::default(), corrector: Corrector::default() };
        std::thread::spawn(move || control.run(rx));
        std::thread::spawn(move || worker.run(job_rx));
        Self { tx }
    }

    pub fn start(&self) {
        let _ = self.tx.send(Cmd::Start);
    }
    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
    pub fn toggle(&self) {
        let _ = self.tx.send(Cmd::Toggle);
    }
    /// Eldobja a folyamatban lévő felvételt.
    pub fn cancel(&self) {
        let _ = self.tx.send(Cmd::Cancel);
    }
}

type Emit = Arc<dyn Fn(Event) + Send + Sync>;

fn phase(emit: &Emit, phase: Phase, message: Option<String>) {
    emit(Event::Phase { phase, message });
}

struct Control {
    source: Box<dyn AudioSource>,
    settings: Arc<RwLock<Settings>>,
    emit: Emit,
    recording: Arc<AtomicBool>,
    jobs: Sender<Job>,
    /// Ment-e már rész átírásra a mostani felvételből.
    parts_sent: bool,
    quiet: Arc<Mutex<Quiet>>,
}

/// Mióta tart a csend. A küszöb a beszélő saját hangerejéhez igazodik.
#[derive(Default)]
struct Quiet {
    loudest: f32,
    /// `None`, amíg még nem hallottunk beszédet: gondolkodási idő alatt nem állunk le.
    last_speech: Option<Instant>,
}

impl Quiet {
    fn hear(&mut self, level: f32) {
        self.loudest = self.loudest.max(level);
        if level > SPEECH_LEVEL && level > self.loudest * 0.15 {
            self.last_speech = Some(Instant::now());
        }
    }
}

impl Control {
    fn run(mut self, rx: Receiver<Cmd>) {
        let mut active: Option<Box<dyn ActiveCapture>> = None;
        // Nyomva tartott billentyűnél a felhasználó dönt, ott nincs automatikus leállás.
        let mut hands_free = false;
        loop {
            let cmd = if active.is_some() {
                rx.recv_timeout(Duration::from_millis(200))
            } else {
                rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match (cmd, active.take()) {
                (Ok(cmd @ (Cmd::Start | Cmd::Toggle)), None) => {
                    hands_free = matches!(cmd, Cmd::Toggle);
                    active = self.begin();
                }
                (Ok(Cmd::Stop | Cmd::Toggle), Some(capture)) => self.finish(capture),
                (Ok(Cmd::Cancel), Some(capture)) => {
                    drop(capture.finish());
                    self.recording.store(false, SeqCst);
                    let _ = self.jobs.send(Job::Discard);
                    phase(&self.emit, Phase::Idle, None);
                }
                (Err(RecvTimeoutError::Timeout), Some(c)) if c.ended() || (hands_free && self.fell_silent()) => {
                    self.finish(c)
                }
                (Err(RecvTimeoutError::Disconnected), _) => return,
                (_, unchanged) => {
                    if let Some(clip) = unchanged.as_ref().and_then(|c| c.take_segment()) {
                        if has_speech(&clip) {
                            self.parts_sent = true;
                            let _ = self.jobs.send(Job::Part(clip));
                        }
                    }
                    active = unchanged;
                }
            }
        }
    }

    fn fell_silent(&self) -> bool {
        let secs = self.settings.read().unwrap().device.auto_stop_secs;
        let last = self.quiet.lock().unwrap().last_speech;
        secs > 0 && last.is_some_and(|t| t.elapsed() >= Duration::from_secs(secs as u64))
    }

    fn begin(&mut self) -> Option<Box<dyn ActiveCapture>> {
        let device = self.settings.read().unwrap().device.input_device.clone();
        let emit = self.emit.clone();
        *self.quiet.lock().unwrap() = Quiet::default();
        let quiet = self.quiet.clone();
        let level: LevelFn = Arc::new(move |value| {
            quiet.lock().unwrap().hear(value);
            emit(Event::Level { value })
        });
        match self.source.start(device.as_deref(), level) {
            Ok(capture) => {
                self.parts_sent = false;
                self.recording.store(true, SeqCst);
                phase(&self.emit, Phase::Recording, None);
                let _ = self.jobs.send(Job::Prepare);
                Some(capture)
            }
            Err(e) => {
                phase(&self.emit, Phase::Error, Some(e.to_string()));
                None
            }
        }
    }

    fn finish(&self, capture: Box<dyn ActiveCapture>) {
        let stopped = Instant::now();
        let clip = capture.finish();
        self.recording.store(false, SeqCst);
        if self.parts_sent {
            let _ = self.jobs.send(Job::Last { clip, stopped });
        } else if clip.duration_ms() < MIN_CLIP_MS {
            phase(&self.emit, Phase::Idle, None);
        } else if clip.peak() < SILENCE_PEAK {
            phase(&self.emit, Phase::Error, Some("Nem érkezett hang a mikrofonból".into()));
        } else {
            let _ = self.jobs.send(Job::Last { clip, stopped });
        }
    }
}

struct Worker {
    stt: Box<dyn SttEngine>,
    formatter: Box<dyn Formatter>,
    sink: Box<dyn TextSink>,
    settings: Arc<RwLock<Settings>>,
    emit: Emit,
    recording: Arc<AtomicBool>,
    draft: Draft,
    corrector: Corrector,
}

impl Worker {
    fn run(mut self, rx: Receiver<Job>) {
        loop {
            match rx.recv_timeout(UNLOAD_AFTER) {
                Ok(Job::Prepare) => {
                    self.stt.prepare();
                    self.corrector.prepare();
                }
                Ok(Job::Discard) => self.draft = Draft::default(),
                // Ha egy rész nem sikerül, a hiba a felvétel végén úgyis kiderül.
                Ok(Job::Part(clip)) => {
                    if let Err(message) = self.transcribe(&clip) {
                        phase(&self.emit, Phase::Error, Some(message));
                    }
                }
                Ok(Job::Last { clip, stopped }) => {
                    if let Err(message) = self.process(clip, stopped) {
                        phase(&self.emit, Phase::Error, Some(message));
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.stt.unload();
                    self.corrector.unload();
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Ha közben új felvétel indult, a pill maradjon a „felvétel” állapotban.
    fn progress(&self, p: Phase) {
        if !self.recording.load(SeqCst) {
            phase(&self.emit, p, None);
        }
    }

    fn transcribe(&mut self, clip: &AudioClip) -> std::result::Result<(), String> {
        let language = self.settings.read().unwrap().profile.language.clone();
        let t = Instant::now();
        let options = SttOptions { language: language.as_deref() };
        let words = self.stt.transcribe(clip, &options).map_err(|e| e.to_string())?;
        self.draft.stt_ms += t.elapsed().as_millis() as u64;
        self.draft.audio_ms += clip.duration_ms();
        self.draft.words.extend(words);
        Ok(())
    }

    fn process(&mut self, clip: AudioClip, stopped: Instant) -> std::result::Result<(), String> {
        self.progress(Phase::Transcribing);
        let last = if has_speech(&clip) { self.transcribe(&clip) } else { Ok(()) };
        let Draft { words, audio_ms, stt_ms } = std::mem::take(&mut self.draft);
        // Az utolsó rész hibája miatt a korábban leírtak ne vesszenek el.
        let raw = join(&words);
        if raw.is_empty() {
            last?;
        }
        let settings = self.settings.read().unwrap().clone();

        self.progress(Phase::Formatting);
        let t = Instant::now();
        // Más nyelvű diktálást a magyar kiejtési szabályok csak elrontanának.
        let hungarian = settings.profile.language.as_deref().is_none_or(|l| l == "hu");
        self.corrector.set_dictionary(&settings.profile.dictionary);
        let corrected = if hungarian { self.corrector.correct(&words) } else { raw.clone() };
        // A formázó hibája miatt ne vesszen el a felismert szöveg.
        let text = self.formatter.format(&corrected, &settings.profile).unwrap_or(corrected);
        let format_ms = t.elapsed().as_millis() as u64;

        if text.is_empty() {
            return Err("Nem hallottam beszédet".into());
        }
        // Kézbesítés előtt jelezzük, így sikertelen beillesztésnél is megvan a szöveg.
        (self.emit)(Event::Result {
            dictation: Dictation {
                raw,
                text: text.clone(),
                audio_ms,
                stt_ms,
                format_ms,
                total_ms: stopped.elapsed().as_millis() as u64,
            },
        });
        self.sink.deliver(&text, &settings)?;
        self.progress(Phase::Done);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{format::RuleFormatter, stt::MockStt, Result};

    struct FakeSource(Vec<i16>);
    struct FakeCapture(Vec<i16>);
    impl AudioSource for FakeSource {
        fn start(&mut self, _: Option<&str>, _: LevelFn) -> Result<Box<dyn ActiveCapture>> {
            Ok(Box::new(FakeCapture(self.0.clone())))
        }
    }
    impl ActiveCapture for FakeCapture {
        fn ended(&self) -> bool {
            false
        }
        fn finish(self: Box<Self>) -> AudioClip {
            AudioClip { samples: self.0 }
        }
    }

    struct SlowStt;
    impl SttEngine for SlowStt {
        fn transcribe(&mut self, _: &AudioClip, _: &SttOptions) -> Result<Vec<Word>> {
            std::thread::sleep(Duration::from_millis(300));
            Ok(vec![Word { text: "lassú".into(), confidence: 1.0 }])
        }
    }

    struct Sink(Sender<String>, bool);
    impl TextSink for Sink {
        fn deliver(&mut self, text: &str, _: &Settings) -> std::result::Result<(), String> {
            let _ = self.0.send(text.into());
            if self.1 { Err("nem ment".into()) } else { Ok(()) }
        }
    }

    fn setup(
        samples: Vec<i16>,
        stt: Box<dyn SttEngine>,
        fail: bool,
    ) -> (Dictator, Receiver<Event>, Receiver<String>) {
        let (ev_tx, ev_rx) = channel();
        let (out_tx, out_rx) = channel();
        let dictator = Dictator::spawn(Parts {
            source: Box::new(FakeSource(samples)),
            stt,
            formatter: Box::new(RuleFormatter),
            sink: Box::new(Sink(out_tx, fail)),
            settings: Default::default(),
            on_event: Arc::new(move |e| {
                let _ = ev_tx.send(e);
            }),
        });
        (dictator, ev_rx, out_rx)
    }

    /// A fázisok sorrendje az első olyanig, amelyik `last`.
    fn phases(rx: &Receiver<Event>, last: Phase) -> Vec<Phase> {
        let mut seen = Vec::new();
        while seen.last() != Some(&last) {
            if let Event::Phase { phase, .. } = rx.recv_timeout(Duration::from_secs(20)).unwrap() {
                seen.push(phase);
            }
        }
        seen
    }

    use Phase::*;

    #[test]
    fn full_run_delivers_formatted_text() {
        let (d, ev, out) = setup(vec![8000; 16_000], Box::new(MockStt), false);
        d.toggle();
        d.toggle();
        assert_eq!(phases(&ev, Done), [Recording, Transcribing, Formatting, Done]);
        let text = out.recv().unwrap();
        assert!(text.starts_with("Ez egy próbaszöveg, a felvétel 1.0 másodperc"), "{text}");
    }

    #[test]
    fn short_silent_and_cancelled_recordings_deliver_nothing() {
        for (samples, end) in [(vec![8000; 100], Idle), (vec![0; 16_000], Error)] {
            let (d, ev, out) = setup(samples, Box::new(MockStt), false);
            d.start();
            d.start(); // az ismételt Start hatástalan
            d.stop();
            assert_eq!(phases(&ev, end), [Recording, end]);
            assert!(out.try_recv().is_err());
        }
        let (d, ev, out) = setup(vec![8000; 16_000], Box::new(MockStt), false);
        d.start();
        d.cancel();
        assert_eq!(phases(&ev, Idle), [Recording, Idle]);
        assert!(out.try_recv().is_err());
    }

    #[test]
    fn failed_delivery_still_reports_the_text() {
        let (d, ev, _out) = setup(vec![8000; 16_000], Box::new(MockStt), true);
        d.start();
        d.stop();
        let events: Vec<Event> =
            std::iter::from_fn(|| ev.recv_timeout(Duration::from_secs(3)).ok()).collect();
        assert!(events.iter().any(|e| matches!(e, Event::Result { .. })));
        assert!(matches!(events.last(), Some(Event::Phase { phase: Error, .. })));
    }

    #[test]
    fn can_record_while_previous_clip_is_processed() {
        let (d, ev, out) = setup(vec![8000; 16_000], Box::new(SlowStt), false);
        d.start();
        d.stop();
        assert_eq!(phases(&ev, Transcribing), [Recording, Transcribing]);
        d.start();
        assert_eq!(phases(&ev, Recording), [Recording]);
        out.recv_timeout(Duration::from_secs(5)).unwrap();
        // A kézbesítés után az első szöveg még jelezné, hogy kész; ezt várjuk ki.
        std::thread::sleep(Duration::from_millis(100));
        d.stop();
        // Az első szöveg Formatting/Done jelzése nem írta felül a futó felvételt.
        assert_eq!(phases(&ev, Done), [Transcribing, Formatting, Done]);
        out.recv_timeout(Duration::from_secs(5)).unwrap();
    }

    /// Az első lekérdezéskor lead egy részt, a végén pedig a maradékot.
    struct PartSource;
    struct PartCapture(std::cell::Cell<bool>);
    impl AudioSource for PartSource {
        fn start(&mut self, _: Option<&str>, _: LevelFn) -> Result<Box<dyn ActiveCapture>> {
            Ok(Box::new(PartCapture(Default::default())))
        }
    }
    impl ActiveCapture for PartCapture {
        fn ended(&self) -> bool {
            false
        }
        fn finish(self: Box<Self>) -> AudioClip {
            AudioClip { samples: vec![8000; 32_000] }
        }
        fn take_segment(&self) -> Option<AudioClip> {
            (!self.0.replace(true)).then(|| AudioClip { samples: vec![8000; 16_000] })
        }
    }

    /// Beszéd, majd csend a jelszinten; magától sosem ér véget.
    struct TalkThenQuiet;
    impl AudioSource for TalkThenQuiet {
        fn start(&mut self, _: Option<&str>, level: LevelFn) -> Result<Box<dyn ActiveCapture>> {
            level(0.1);
            level(0.006); // zaj: a beszédhez képest csend
            Ok(Box::new(FakeCapture(vec![8000; 16_000])))
        }
    }

    #[test]
    fn hands_free_recording_stops_after_silence_but_push_to_talk_does_not() {
        for toggled in [true, false] {
            let (ev_tx, ev) = channel();
            let (out_tx, out) = channel();
            let mut settings = Settings::default();
            settings.device.auto_stop_secs = 1;
            let d = Dictator::spawn(Parts {
                source: Box::new(TalkThenQuiet),
                stt: Box::new(MockStt),
                formatter: Box::new(RuleFormatter),
                sink: Box::new(Sink(out_tx, false)),
                settings: Arc::new(RwLock::new(settings)),
                on_event: Arc::new(move |e| {
                    let _ = ev_tx.send(e);
                }),
            });
            if toggled { d.toggle() } else { d.start() }
            assert_eq!(phases(&ev, Recording), [Recording]);
            assert_eq!(out.recv_timeout(Duration::from_secs(3)).is_ok(), toggled);
        }
    }

    struct LengthStt;
    impl SttEngine for LengthStt {
        fn transcribe(&mut self, clip: &AudioClip, _: &SttOptions) -> Result<Vec<Word>> {
            Ok(vec![Word { text: clip.duration_ms().to_string(), confidence: 1.0 }])
        }
    }

    #[test]
    fn parts_are_joined_in_order_and_dropped_on_cancel() {
        let (ev_tx, ev) = channel();
        let (out_tx, out) = channel();
        let d = Dictator::spawn(Parts {
            source: Box::new(PartSource),
            stt: Box::new(LengthStt),
            formatter: Box::new(RuleFormatter),
            sink: Box::new(Sink(out_tx, false)),
            settings: Default::default(),
            on_event: Arc::new(move |e| {
                let _ = ev_tx.send(e);
            }),
        });
        let wait_for_part = || std::thread::sleep(Duration::from_millis(500));
        d.start();
        wait_for_part();
        d.cancel();
        assert_eq!(phases(&ev, Idle), [Recording, Idle]);
        d.start();
        wait_for_part();
        d.stop();
        assert_eq!(phases(&ev, Done), [Recording, Transcribing, Formatting, Done]);
        assert_eq!(out.recv().unwrap(), "1000 2000.");
    }
}
