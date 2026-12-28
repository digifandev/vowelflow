use crate::Result;
use std::sync::Arc;

pub const SAMPLE_RATE: u32 = 16_000;
/// Egy felvétel legfeljebb 10 perc (~19 MB).
pub const MAX_SAMPLES: usize = SAMPLE_RATE as usize * 600;

/// 16 kHz-es mono felvétel. i16, mert fele annyi memória, mint az f32.
#[derive(Clone, Debug, Default)]
pub struct AudioClip {
    pub samples: Vec<i16>,
}

impl AudioClip {
    pub fn duration_ms(&self) -> u64 {
        self.samples.len() as u64 * 1000 / SAMPLE_RATE as u64
    }

    /// Legnagyobb kitérés 0 és 1 között.
    pub fn peak(&self) -> f32 {
        self.samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) as f32 / 32768.0
    }
}

/// Jelszint-visszajelzés (RMS, 0..1), nagyjából másodpercenként húszszor.
pub type LevelFn = Arc<dyn Fn(f32) + Send + Sync>;

/// Hangforrás. Asztalon a mikrofon, mobilon a natív réteg, tesztben egy előre gyártott klip.
pub trait AudioSource: Send {
    fn start(&mut self, device: Option<&str>, level: LevelFn) -> Result<Box<dyn ActiveCapture>>;
}

pub trait ActiveCapture {
    /// Igaz, ha a felvétel magától véget ért (elérte a maximumot vagy eltűnt az eszköz).
    fn ended(&self) -> bool;
    fn finish(self: Box<Self>) -> AudioClip;

    /// Felvétel közben leválasztja a már biztosan lezárt részt, hogy azt azonnal
    /// át lehessen írni. A `finish` csak a maradékot adja vissza.
    fn take_segment(&self) -> Option<AudioClip> {
        None
    }
}

/// 20 ms.
const FRAME: usize = SAMPLE_RATE as usize / 50;

/// Keretenkénti hangerő és az a szint, amely alatt csendnek számít. A küszöb a beszélő
/// saját hangerejéhez igazodik, így halk mikrofonnal is működik.
fn loudness(samples: &[i16]) -> (Vec<f32>, f32) {
    let rms: Vec<f32> = samples
        .chunks_exact(FRAME)
        .map(|f| (f.iter().map(|s| (*s as f32).powi(2)).sum::<f32>() / FRAME as f32).sqrt())
        .collect();
    let mut sorted = rms.clone();
    sorted.sort_by(f32::total_cmp);
    let loud = sorted.get(sorted.len() * 9 / 10).copied().unwrap_or(0.0);
    (rms, loud * 0.08)
}

/// Levágja a szélső csendet, 0,2 másodperc ráhagyással a halk szókezdeteknek.
pub fn trim_silence(samples: &[i16]) -> &[i16] {
    const MARGIN: usize = 10;
    let (rms, quiet) = loudness(samples);
    let loud = |level: &f32| *level > quiet;
    let (Some(first), Some(last)) = (rms.iter().position(loud), rms.iter().rposition(loud)) else {
        return samples;
    };
    let end = ((last + 1 + MARGIN) * FRAME).min(samples.len());
    &samples[first.saturating_sub(MARGIN) * FRAME..end]
}

/// Hol vágható el a felvétel: egy legalább 0,7 másodperces szünet közepén, de csak ha
/// előtte van 20 másodperc: méréseink szerint rövidebb darabokból a modell pontatlanabb.
pub fn split_at_pause(samples: &[i16]) -> Option<usize> {
    const PAUSE_FRAMES: usize = 35;
    const MIN_FRAMES: usize = 50 * 20;
    if samples.len() < FRAME * MIN_FRAMES {
        return None;
    }
    let (rms, quiet) = loudness(samples);
    let mut run = 0;
    for (i, level) in rms.iter().enumerate() {
        run = if *level <= quiet { run + 1 } else { 0 };
        if run >= PAUSE_FRAMES && i >= MIN_FRAMES {
            return Some((i + 1 - run / 2) * FRAME);
        }
    }
    None
}

#[cfg(feature = "mic")]
pub use mic::{input_devices, InputDevice, Microphone};

#[cfg(feature = "mic")]
mod mic {
    use super::*;
    use crate::{resample::Resampler, Error};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{ErrorKind, FromSample, Sample, SampleFormat, SizedSample, StreamConfig};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed, Ordering::SeqCst};
    use std::sync::Mutex;
    use std::thread::JoinHandle;
    use std::time::Duration;

    /// Leállítás után még ennyi ideig rögzítünk, hogy az utolsó szótag ne vesszen el.
    const TAIL: Duration = Duration::from_millis(100);
    const DRAIN_INTERVAL: Duration = Duration::from_millis(15);

    fn audio_err(e: impl std::fmt::Display) -> Error {
        Error::Audio(e.to_string())
    }

    #[derive(Clone, Debug, serde::Serialize)]
    pub struct InputDevice {
        pub id: String,
        pub name: String,
    }

    pub fn input_devices() -> Result<Vec<InputDevice>> {
        Ok(cpal::default_host()
            .input_devices()
            .map_err(audio_err)?
            .filter_map(|d| {
                let id = d.id().ok()?.to_string();
                let name = d.description().map_or_else(|_| id.clone(), |x| x.name().to_owned());
                Some(InputDevice { id, name })
            })
            .collect())
    }

    /// Az operációs rendszer mikrofonja. Csak felvétel közben tartja nyitva az eszközt.
    #[derive(Default)]
    pub struct Microphone;

    struct MicCapture {
        stream: cpal::Stream,
        stop: Arc<AtomicBool>,
        failed: Arc<AtomicBool>,
        full: Arc<AtomicBool>,
        drain: JoinHandle<()>,
        samples: Arc<Mutex<Vec<i16>>>,
    }

    impl AudioSource for Microphone {
        fn start(&mut self, device: Option<&str>, level: LevelFn) -> Result<Box<dyn ActiveCapture>> {
            let host = cpal::default_host();
            // Ha a kiválasztott mikrofont kihúzták, az alapértelmezettel megyünk tovább.
            let device = device
                .and_then(|id| host.device_by_id(&id.parse().ok()?))
                .or_else(|| host.default_input_device())
                .ok_or_else(|| Error::Audio("nem található mikrofon".into()))?;
            let supported = device.default_input_config().map_err(audio_err)?;
            let format = supported.sample_format();
            let config: StreamConfig = supported.into();
            let rate = config.sample_rate;

            let (tx, rx) = rtrb::RingBuffer::<f32>::new(rate as usize * 2);
            let (stop, failed, full) = <(Arc<AtomicBool>, Arc<AtomicBool>, Arc<AtomicBool>)>::default();
            let f = failed.clone();
            let stream = match format {
                SampleFormat::F32 => open::<f32>(&device, config, tx, f),
                SampleFormat::I16 => open::<i16>(&device, config, tx, f),
                SampleFormat::U16 => open::<u16>(&device, config, tx, f),
                SampleFormat::I32 => open::<i32>(&device, config, tx, f),
                other => Err(Error::Audio(format!("nem támogatott mintaformátum: {other}"))),
            }?;
            stream.play().map_err(audio_err)?;
            let samples = Arc::new(Mutex::new(Vec::with_capacity(SAMPLE_RATE as usize * 15)));
            let (s, fl, out) = (stop.clone(), full.clone(), samples.clone());
            let drain = std::thread::Builder::new()
                .name("hangtoll-drain".into())
                .spawn(move || drain_loop(rx, rate, &s, &fl, &out, level))
                .map_err(audio_err)?;
            Ok(Box::new(MicCapture { stream, stop, failed, full, drain, samples }))
        }
    }

    impl ActiveCapture for MicCapture {
        fn ended(&self) -> bool {
            self.failed.load(Relaxed) || self.full.load(Relaxed)
        }

        fn finish(self: Box<Self>) -> AudioClip {
            if !self.ended() {
                std::thread::sleep(TAIL);
            }
            drop(self.stream);
            self.stop.store(true, SeqCst);
            let _ = self.drain.join();
            AudioClip { samples: std::mem::take(&mut *self.samples.lock().unwrap()) }
        }

        fn take_segment(&self) -> Option<AudioClip> {
            let mut samples = self.samples.lock().unwrap();
            let rest = split_at_pause(&samples).map(|cut| samples.split_off(cut))?;
            Some(AudioClip { samples: std::mem::replace(&mut *samples, rest) })
        }
    }

    fn open<T>(
        device: &cpal::Device,
        config: StreamConfig,
        mut tx: rtrb::Producer<f32>,
        failed: Arc<AtomicBool>,
    ) -> Result<cpal::Stream>
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        let channels = config.channels.max(1) as usize;
        device
            .build_input_stream(
                config,
                // Valós idejű szál: itt nem szabad memóriát foglalni vagy zárolni.
                move |data: &[T], _| {
                    for frame in data.chunks_exact(channels) {
                        let sum: f32 = frame.iter().map(|s| f32::from_sample(*s)).sum();
                        let _ = tx.push(sum / channels as f32);
                    }
                },
                move |e| match e.kind() {
                    ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
                    _ => failed.store(true, Relaxed),
                },
                None,
            )
            .map_err(audio_err)
    }

    fn drain_loop(
        mut rx: rtrb::Consumer<f32>,
        rate: u32,
        stop: &AtomicBool,
        full: &AtomicBool,
        out: &Mutex<Vec<i16>>,
        level: LevelFn,
    ) {
        let mut resampler = Resampler::new(rate, SAMPLE_RATE);
        let mut total = 0;
        let mut block = Vec::with_capacity(rate as usize / 10);
        let level_window = rate as usize / 20;
        let (mut energy, mut counted) = (0.0f32, 0usize);
        loop {
            // A stop jelzőt az ürítés előtt olvassuk, így az utolsó kör mindent elvisz.
            let last = stop.load(SeqCst);
            block.clear();
            while let Ok(s) = rx.pop() {
                block.push(s);
                energy += s * s;
                counted += 1;
                if counted >= level_window {
                    level((energy / counted as f32).sqrt().min(1.0));
                    (energy, counted) = (0.0, 0);
                }
            }
            let mut samples = out.lock().unwrap();
            let before = samples.len();
            if total < MAX_SAMPLES {
                resampler.process(&block, |s| samples.push(to_i16(s)));
                total += samples.len() - before;
            } else {
                full.store(true, Relaxed);
            }
            if last {
                resampler.flush(|s| samples.push(to_i16(s)));
                return;
            }
            drop(samples);
            std::thread::sleep(DRAIN_INTERVAL);
        }
    }

    fn to_i16(s: f32) -> i16 {
        (s.clamp(-1.0, 1.0) * 32767.0) as i16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f32, amplitude: f32) -> Vec<i16> {
        (0..(seconds * 16_000.0) as usize).map(|i| ((i as f32 * 0.3).sin() * amplitude) as i16).collect()
    }

    #[test]
    fn splits_only_in_a_real_pause_after_enough_speech() {
        // Halk mikrofon (3%), háttérzajjal a szünetben.
        let speech = |s| tone(s, 1000.0);
        let pause = |s| tone(s, 30.0);
        assert_eq!(split_at_pause(&[speech(12.0), pause(1.0), speech(1.0)].concat()), None);
        assert_eq!(split_at_pause(&[speech(21.0), pause(0.4), speech(2.0)].concat()), None);
        let cut = split_at_pause(&[speech(21.0), pause(1.0), speech(2.0)].concat()).unwrap();
        assert!((21 * 16_000..22 * 16_000).contains(&cut), "{cut}");
        assert_eq!(split_at_pause(&vec![0; 1000]), None);
    }

    #[test]
    fn trims_edges_but_keeps_inner_pauses() {
        let clip = [vec![0; 16_000], tone(1.0, 900.0), vec![0; 8_000], tone(1.0, 900.0), vec![0; 16_000]].concat();
        assert_eq!(trim_silence(&clip).len(), 40_000 + 2 * 3_200);
        assert_eq!(trim_silence(&[0; 5000]).len(), 5000);
        assert_eq!(trim_silence(&[]).len(), 0);
    }
}
