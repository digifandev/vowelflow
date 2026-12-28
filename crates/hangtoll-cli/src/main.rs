//! A mag kipróbálása grafikus felület nélkül.

use hangtoll_core::audio::{input_devices, split_at_pause, AudioClip, Microphone, SAMPLE_RATE};
use hangtoll_core::correct::Corrector;
use hangtoll_core::format::RuleFormatter;
use hangtoll_core::model::ModelStore;
use hangtoll_core::parakeet::Parakeet;
use hangtoll_core::pipeline::{Dictator, Event, Parts, Phase, TextSink};
use hangtoll_core::settings::Settings;
use hangtoll_core::stt::{join, SttEngine, SttOptions, Word};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc, RwLock};
use std::time::{Duration, Instant};

const USAGE: &str = "Használat:
  hangtoll-cli devices
  hangtoll-cli install MODELLMAPPA
  hangtoll-cli file MODELLMAPPA HANG.wav [TOVÁBBI.wav ...]
  hangtoll-cli words MODELLMAPPA HANG.wav [TOVÁBBI.wav ...]
  hangtoll-cli correct < A_words_PARANCS_KIMENETE
  hangtoll-cli rec MODELLMAPPA [--seconds N] [--device ID]";

struct Stdout;

impl TextSink for Stdout {
    fn deliver(&mut self, text: &str, _: &Settings) -> Result<(), String> {
        println!("{text}");
        Ok(())
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or(USAGE)?;
    if command == "devices" {
        for d in input_devices().map_err(|e| e.to_string())? {
            println!("{}\n    {}", d.name, d.id);
        }
        return Ok(());
    }
    if command == "correct" {
        let mut corrector = Corrector::default();
        for line in std::io::stdin().lines() {
            let line = line.map_err(|e| e.to_string())?;
            let words: Vec<Word> = line
                .split_whitespace()
                .filter_map(|w| w.rsplit_once('|'))
                .map(|(w, p)| Word { text: w.into(), confidence: p.parse().unwrap_or(1.0) })
                .collect();
            println!("{}", corrector.correct(&words));
        }
        return Ok(());
    }
    let store = ModelStore::new(args.next().ok_or(USAGE)?);
    match command.as_str() {
        "install" => store
            .install(&|done| eprint!("\r{} MB", done / 1_000_000), &AtomicBool::new(false))
            .map_err(|e| e.to_string()),
        "file" | "words" => {
            let mut stt = Parakeet::new(store);
            for path in args {
                let clip = read_wav(Path::new(&path)).map_err(|e| format!("{path}: {e}"))?;
                let t = Instant::now();
                let options = SttOptions { language: None };
                // Ugyanúgy darabolunk, mint élő diktáláskor.
                let mut rest = clip.samples.clone();
                let mut parts = Vec::new();
                while !rest.is_empty() {
                    let tail = split_at_pause(&rest).map_or_else(Vec::new, |cut| rest.split_off(cut));
                    let part = AudioClip { samples: std::mem::replace(&mut rest, tail) };
                    parts.extend(stt.transcribe(&part, &options).map_err(|e| e.to_string())?);
                }
                if command == "words" {
                    let words: Vec<_> =
                        parts.iter().map(|w| format!("{}|{:.3}", w.text, w.confidence)).collect();
                    println!("{}", words.join(" "));
                } else {
                    println!("{}", join(&parts));
                }
                eprintln!("hang {} ms | STT {} ms", clip.duration_ms(), t.elapsed().as_millis());
            }
            Ok(())
        }
        "rec" => {
            let (mut seconds, mut settings) = (4.0, Settings::default());
            while let Some(flag) = args.next() {
                let value = args.next().ok_or(USAGE)?;
                match flag.as_str() {
                    "--seconds" => {
                        seconds = value.parse().ok().filter(|s| (0.0..=600.0).contains(s)).ok_or(USAGE)?
                    }
                    "--device" => settings.device.input_device = Some(value),
                    _ => return Err(USAGE.into()),
                }
            }
            record(seconds, settings, Box::new(Parakeet::new(store)))
        }
        _ => Err(USAGE.into()),
    }
}

fn read_wav(path: &Path) -> Result<AudioClip, String> {
    let mut reader = hound::WavReader::open(path).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    if spec.sample_rate != SAMPLE_RATE || spec.channels != 1 {
        return Err("16 kHz-es mono WAV kell".into());
    }
    let samples: Result<Vec<i16>, _> = match spec.sample_format {
        hound::SampleFormat::Int => reader.samples::<i16>().collect(),
        hound::SampleFormat::Float => {
            reader.samples::<f32>().map(|s| s.map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)).collect()
        }
    };
    Ok(AudioClip { samples: samples.map_err(|e| e.to_string())? })
}

fn record(seconds: f32, settings: Settings, stt: Box<dyn SttEngine>) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let dictator = Dictator::spawn(Parts {
        source: Box::new(Microphone),
        stt,
        formatter: Box::new(RuleFormatter),
        sink: Box::new(Stdout),
        settings: Arc::new(RwLock::new(settings)),
        on_event: Arc::new(move |e| {
            let _ = tx.send(e);
        }),
    });
    dictator.start();
    for event in rx {
        match event {
            Event::Phase { phase: Phase::Recording, .. } => {
                eprintln!("Felvétel {seconds} másodpercig…");
                let d = dictator.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs_f32(seconds));
                    d.stop();
                });
            }
            Event::Result { dictation: d } => eprintln!(
                "hang {} ms | STT {} ms | formázás {} ms | leállítástól {} ms",
                d.audio_ms, d.stt_ms, d.format_ms, d.total_ms
            ),
            Event::Phase { phase: Phase::Done | Phase::Idle, .. } => return Ok(()),
            Event::Phase { phase: Phase::Error, message } => return Err(message.unwrap_or_default()),
            _ => {}
        }
    }
    Ok(())
}
