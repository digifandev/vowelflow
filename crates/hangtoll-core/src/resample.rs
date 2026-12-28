//! Folyamatos (blokkonként etethető) polifázisú újramintavételező.
//! Az aluláteresztő szűrő azért kell, hogy 48→16 kHz-nél ne legyen aliasing.

use std::f64::consts::PI;

/// Nullátmenetek száma a sinc mag egyik oldalán.
const ZERO_CROSSINGS: f64 = 12.0;

pub struct Resampler {
    /// Kimeneti fázisok száma (L) és bemeneti lépés (M): out/in = L/M.
    l: usize,
    m: usize,
    taps: usize,
    /// `l` darab, egyenként `taps` hosszú szűrő egymás után.
    bank: Vec<f32>,
    buf: Vec<f32>,
    /// A következő kimeneti minta helye `1/l` bemeneti mintában, `buf` elejéhez képest.
    pos: usize,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        assert!(from > 0 && to > 0);
        let g = gcd(from, to);
        let (l, m) = ((to / g) as usize, (from / g) as usize);
        // Vágás a kisebbik Nyquist alatt kicsivel, a bemeneti mintavételhez viszonyítva.
        let cutoff = (to as f64 / from as f64).min(1.0) * 0.92;
        let half = (ZERO_CROSSINGS / cutoff).ceil() as usize;
        let taps = 2 * half;
        let mut bank = Vec::with_capacity(l * taps);
        for phase in 0..l {
            let frac = phase as f64 / l as f64;
            let row: Vec<f64> = (0..taps)
                .map(|i| {
                    let x = i as f64 - (half as f64 - 1.0) - frac;
                    let window = 0.5 + 0.5 * (PI * x / half as f64).cos();
                    sinc(x * cutoff) * if x.abs() < half as f64 { window } else { 0.0 }
                })
                .collect();
            let sum: f64 = row.iter().sum();
            bank.extend(row.iter().map(|v| (v / sum) as f32));
        }
        // Kezdeti csend, hogy az első kimenet az első bemeneti mintára essen.
        Self { l, m, taps, bank, buf: vec![0.0; half - 1], pos: 0 }
    }

    pub fn process(&mut self, input: &[f32], mut out: impl FnMut(f32)) {
        self.buf.extend_from_slice(input);
        loop {
            let (start, phase) = (self.pos / self.l, self.pos % self.l);
            let Some(window) = self.buf.get(start..start + self.taps) else { break };
            let row = &self.bank[phase * self.taps..][..self.taps];
            out(window.iter().zip(row).map(|(a, b)| a * b).sum());
            self.pos += self.m;
        }
        let used = (self.pos / self.l).min(self.buf.len());
        self.buf.drain(..used);
        self.pos -= used * self.l;
    }

    /// A szűrőben maradt utolsó minták kitolása.
    pub fn flush(&mut self, out: impl FnMut(f32)) {
        self.process(&vec![0.0; self.taps / 2], out);
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 { 1.0 } else { (PI * x).sin() / (PI * x) }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 s szinuszt mintavételez át kis blokkokban; a kimenet hosszát és RMS-ét adja.
    fn run(from: u32, hz: f64) -> (usize, f32) {
        let input: Vec<f32> =
            (0..from).map(|i| (2.0 * PI * hz * i as f64 / from as f64).sin() as f32).collect();
        let mut r = Resampler::new(from, 16_000);
        let mut out = Vec::new();
        for block in input.chunks(441) {
            r.process(block, |s| out.push(s));
        }
        r.flush(|s| out.push(s));
        let mid = &out[1000..out.len() - 1000];
        let rms = (mid.iter().map(|s| s * s).sum::<f32>() / mid.len() as f32).sqrt();
        (out.len(), rms)
    }

    #[test]
    fn keeps_speech_band_and_length() {
        for from in [8_000, 16_000, 44_100, 48_000, 96_000] {
            let (len, rms) = run(from, 1_000.0);
            assert!((len as i64 - 16_000).abs() <= 20, "{from}: {len}");
            assert!((rms - 0.7071).abs() < 0.01, "{from}: {rms}");
        }
    }

    #[test]
    fn removes_frequencies_that_would_alias() {
        for from in [44_100, 48_000] {
            let (_, rms) = run(from, 11_000.0);
            assert!(rms < 0.005, "{from}: {rms}");
        }
    }
}
