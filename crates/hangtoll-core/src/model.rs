//! A beszédfelismerő motor és a modell letöltése, ellenőrzése és helye a lemezen.
//!
//! A letöltést a rendszer `curl`, a kicsomagolást a rendszer `tar` programja végzi
//! (mindkettő része a Windows 10/11-nek), így nem kell saját TLS- és zip-könyvtár.

use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

struct Asset {
    url: &'static str,
    sha256: &'static str,
    size: u64,
}

/// NVIDIA Parakeet TDT 0.6B v3 (CC-BY-4.0), 25 európai nyelv, köztük a magyar.
const MODEL: Asset = Asset {
    url: "https://huggingface.co/ggml-org/parakeet-GGUF/resolve/main/ggml-parakeet-tdt-0.6b-v3-q4_0.bin",
    sha256: "aa7fe2f5fb47d863ca23e8b1d490632d63a2599f515268b6d6bd656158dad45e",
    size: 355615679,
};

/// whisper.cpp (MIT). A verzió rögzített: a `parakeet.rs` struktúrái ehhez igazodnak.
#[cfg(windows)]
const ENGINE: Asset = Asset {
    url: "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip",
    sha256: "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b",
    size: 9168428,
};
#[cfg(not(windows))]
const ENGINE: Asset = Asset {
    url: "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-ubuntu-x64.tar.gz",
    sha256: "a6199027fe5b4239c84171d2bca4c0ff44ec86a515494d5a39b237b212d429bd",
    size: 10413708,
};

#[cfg(windows)]
pub(crate) const LIBRARIES: [&str; 2] = ["ggml.dll", "parakeet.dll"];
#[cfg(not(windows))]
pub(crate) const LIBRARIES: [&str; 2] = ["libggml.so", "libparakeet.so"];

/// A teljes letöltés mérete bájtban.
pub const DOWNLOAD_SIZE: u64 = MODEL.size + ENGINE.size;

#[derive(Clone, Debug)]
pub struct ModelStore {
    dir: PathBuf,
}

impl ModelStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn model(&self) -> PathBuf {
        self.dir.join("parakeet-v3-q4_0.bin")
    }

    pub fn engine(&self) -> PathBuf {
        self.dir.join("engine-b5907")
    }

    /// A végleges nevek csak sikeres ellenőrzés után jönnek létre, ezért elég a létezésük.
    pub fn installed(&self) -> bool {
        self.model().is_file() && LIBRARIES.iter().all(|l| self.engine().join(l).exists())
    }

    /// Letölti, ami hiányzik. Megszakítás után ott folytatja, ahol abbahagyta.
    pub fn install(&self, progress: &dyn Fn(u64), cancel: &AtomicBool) -> Result<()> {
        std::fs::create_dir_all(&self.dir).map_err(io)?;
        if !LIBRARIES.iter().all(|l| self.engine().join(l).exists()) {
            let archive = self.dir.join("engine.download");
            download(&ENGINE, &archive, progress, cancel)?;
            let unpacked = unpack(&archive, &self.engine());
            let _ = std::fs::remove_file(&archive);
            unpacked?;
        }
        if !self.model().is_file() {
            let part = self.dir.join("model.download");
            download(&MODEL, &part, &|done| progress(ENGINE.size + done), cancel)?;
            std::fs::rename(&part, self.model()).map_err(io)?;
        }
        progress(DOWNLOAD_SIZE);
        Ok(())
    }
}

fn io(e: std::io::Error) -> Error {
    Error::Model(e.to_string())
}

/// Windowson a rendszermappából indítjuk, hogy a PATH-on lévő másik változat ne zavarjon be.
fn system_tool(name: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let mut command = Command::new(Path::new(&root).join("System32").join(format!("{name}.exe")));
        command.creation_flags(CREATE_NO_WINDOW);
        command
    }
    #[cfg(not(windows))]
    Command::new(name)
}

fn download(asset: &Asset, dest: &Path, progress: &dyn Fn(u64), cancel: &AtomicBool) -> Result<()> {
    let len = || std::fs::metadata(dest).map_or(0, |m| m.len());
    if len() != asset.size {
        let mut curl = system_tool("curl")
            .args(["--location", "--fail", "--silent", "--show-error", "--proto", "=https"])
            .args(["--retry", "3", "--connect-timeout", "20", "--continue-at", "-", "--output"])
            .arg(dest)
            .arg(asset.url)
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Error::Model(format!("nem indul a curl: {e}")))?;
        let status = loop {
            if cancel.load(Relaxed) {
                let _ = curl.kill();
                let _ = curl.wait();
                return Err(Error::Model("megszakítva".into()));
            }
            progress(len().min(asset.size));
            match curl.try_wait().map_err(io)? {
                Some(status) => break status,
                None => std::thread::sleep(Duration::from_millis(200)),
            }
        };
        if !status.success() {
            let mut message = String::new();
            if let Some(mut stderr) = curl.stderr.take() {
                let _ = stderr.read_to_string(&mut message);
            }
            return Err(Error::Model(message.trim().to_owned()));
        }
    }
    if sha256(dest).map_err(io)? != asset.sha256 {
        let _ = std::fs::remove_file(dest);
        return Err(Error::Model("a letöltött fájl sérült, próbáld újra".into()));
    }
    Ok(())
}

fn sha256(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 1 << 20];
    loop {
        match file.read(&mut buf)? {
            0 => break,
            n => hash.update(&buf[..n]),
        }
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Csak a felismeréshez szükséges könyvtárakat tartja meg, a példaprogramokat nem.
fn unpack(archive: &Path, engine: &Path) -> Result<()> {
    let tmp = engine.with_extension("tmp");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(io)?;
    let status = system_tool("tar").arg("-xf").arg(archive).arg("-C").arg(&tmp).status().map_err(io)?;
    if !status.success() {
        return Err(Error::Model("a motor kicsomagolása nem sikerült".into()));
    }
    std::fs::create_dir_all(engine).map_err(io)?;
    let mut pending = vec![tmp.clone()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).map_err(io)? {
            let entry = entry.map_err(io)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let library = name.ends_with(".dll") || name.contains(".so");
            if entry.file_type().map_err(io)?.is_dir() {
                pending.push(entry.path());
            } else if library && (name.contains("ggml") || name.contains("parakeet")) {
                std::fs::rename(entry.path(), engine.join(name)).map_err(io)?;
            }
        }
    }
    std::fs::remove_dir_all(&tmp).map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_download_is_rejected_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x");
        std::fs::write(&file, b"abc").unwrap();
        let mut asset = Asset {
            url: "https://invalid.invalid/",
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            size: 3,
        };
        download(&asset, &file, &|_| {}, &AtomicBool::new(false)).unwrap();
        asset.sha256 = "00";
        assert!(download(&asset, &file, &|_| {}, &AtomicBool::new(false)).is_err());
        assert!(!file.exists());
        assert!(!ModelStore::new(dir.path()).installed());
    }
}
