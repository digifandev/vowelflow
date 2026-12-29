//! Diktálási előzmények és statisztika. Mindkettő egy-egy fájl a felhasználó gépén.
//!
//! Az előzmény soronként egy JSON-bejegyzés: új szövegnél elég a végére írni, és egy sérült
//! sor nem viszi magával a többit. A statisztika csak számokat tárol, szöveget nem.

use crate::settings::write_atomic;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

/// Ennél több bejegyzésből a legrégebbi, meg nem jelölt esik ki.
const MAX_ENTRIES: usize = 5_000;
const DAY_MS: u64 = 86_400_000;
const HOUR_MS: u64 = 3_600_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    pub id: u64,
    /// Unix-idő ezredmásodpercben.
    pub at: u64,
    pub text: String,
    pub audio_ms: u64,
    pub total_ms: u64,
    pub starred: bool,
    /// Kikapcsolt mentésnél készült: csak a program futása alatt él.
    #[serde(skip_deserializing)]
    pub temporary: bool,
}

pub struct History {
    path: PathBuf,
    /// A legrégebbi van elöl.
    entries: Vec<Entry>,
}

fn io(e: impl std::fmt::Display) -> Error {
    Error::History(e.to_string())
}

impl History {
    /// A sérült sorokat kihagyja, de előbb az egész fájlt elteszi `.bad` néven.
    pub fn load(path: PathBuf) -> Result<Self> {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(io(e)),
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut entries = Vec::new();
        let mut damaged = false;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            match serde_json::from_str::<Entry>(line) {
                Ok(entry) => entries.push(entry),
                Err(_) => damaged = true,
            }
        }
        let history = Self { path, entries };
        if damaged {
            std::fs::copy(&history.path, history.path.with_extension("jsonl.bad")).map_err(io)?;
            history.rewrite()?;
        }
        Ok(history)
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Új bejegyzést vesz fel, és visszaadja a kapott azonosítóval. A listába akkor is
    /// bekerül, ha a lemezre írás nem sikerül; ezt a második érték jelzi.
    pub fn add(&mut self, mut entry: Entry) -> (Entry, Result<()>) {
        entry.id = self.entries.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        self.entries.push(entry.clone());
        let saved = if self.entries.len() > MAX_ENTRIES {
            let oldest = self.entries.iter().position(|e| !e.starred).unwrap_or(0);
            self.entries.remove(oldest);
            self.rewrite()
        } else if entry.temporary {
            Ok(())
        } else {
            self.append(&entry)
        };
        (entry, saved)
    }

    pub fn update(&mut self, id: u64, text: String, starred: bool) -> Result<()> {
        let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) else { return Ok(()) };
        entry.text = text;
        entry.starred = starred;
        self.rewrite()
    }

    pub fn remove(&mut self, ids: &[u64]) -> Result<()> {
        self.entries.retain(|e| !ids.contains(&e.id));
        self.rewrite()
    }

    pub fn clear(&mut self) -> Result<()> {
        self.entries.clear();
        self.rewrite()
    }

    /// Törli a megadott napnál régebbieket. A megjelöltek maradnak, a 0 azt jelenti: örökre.
    pub fn prune(&mut self, keep_days: u32, now_ms: u64) -> Result<()> {
        let oldest = now_ms.saturating_sub(keep_days as u64 * DAY_MS);
        let before = self.entries.len();
        if keep_days > 0 {
            self.entries.retain(|e| e.starred || e.at >= oldest);
        }
        if self.entries.len() == before { Ok(()) } else { self.rewrite() }
    }

    fn append(&self, entry: &Entry) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let mut line = serde_json::to_vec(entry).map_err(io)?;
        line.push(b'\n');
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut f| f.write_all(&line))
            .map_err(io)
    }

    fn rewrite(&self) -> Result<()> {
        let mut out = Vec::new();
        for entry in self.entries.iter().filter(|e| !e.temporary) {
            serde_json::to_writer(&mut out, entry).map_err(io)?;
            out.push(b'\n');
        }
        write_atomic(&self.path, &out).map_err(io)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Hour {
    /// Az óra sorszáma 1970 óta (UTC). A helyi napokra a felület bontja.
    pub hour: u64,
    pub words: u64,
    pub audio_ms: u64,
    pub count: u64,
}

pub struct Stats {
    path: PathBuf,
    hours: BTreeMap<u64, Hour>,
}

impl Stats {
    pub fn load(path: PathBuf) -> Self {
        let hours: Vec<Hour> = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                let _ = std::fs::rename(&path, path.with_extension("json.bad"));
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        Self { path, hours: hours.into_iter().map(|h| (h.hour, h)).collect() }
    }

    pub fn hours(&self) -> Vec<Hour> {
        self.hours.values().copied().collect()
    }

    pub fn add(&mut self, entry: &Entry) -> Result<()> {
        let hour = entry.at / HOUR_MS;
        let slot = self.hours.entry(hour).or_insert(Hour { hour, ..Default::default() });
        slot.words += entry.text.split_whitespace().count() as u64;
        slot.audio_ms += entry.audio_ms;
        slot.count += 1;
        self.save()
    }

    pub fn clear(&mut self) -> Result<()> {
        self.hours.clear();
        self.save()
    }

    fn save(&self) -> Result<()> {
        write_atomic(&self.path, &serde_json::to_vec(&self.hours()).map_err(io)?).map_err(io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(at: u64, text: &str) -> Entry {
        Entry { at, text: text.into(), audio_ms: 1000, ..Default::default() }
    }

    #[test]
    fn survives_restart_with_edits_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("uj/history.jsonl");
        let mut h = History::load(path.clone()).unwrap();
        for text in ["első", "második\nsor", "harmadik"] {
            h.add(entry(5, text)).1.unwrap();
        }
        h.update(2, "javított".into(), true).unwrap();
        h.remove(&[1]).unwrap();
        let (added, _) = h.add(entry(6, "negyedik"));
        assert_eq!(added.id, 4);
        let again = History::load(path).unwrap();
        assert_eq!(again.entries(), h.entries());
        assert_eq!(again.entries()[0].text, "javított");
        assert!(again.entries()[0].starred);
    }

    #[test]
    fn temporary_entries_never_reach_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.jsonl");
        let mut h = History::load(path.clone()).unwrap();
        h.add(entry(1, "marad")).1.unwrap();
        h.add(Entry { temporary: true, ..entry(2, "titok") }).1.unwrap();
        h.update(1, "marad!".into(), false).unwrap();
        assert_eq!(h.entries().len(), 2);
        assert!(!std::fs::read_to_string(&path).unwrap().contains("titok"));
    }

    #[test]
    fn prune_keeps_starred_and_recent() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::load(dir.path().join("history.jsonl")).unwrap();
        let now = 100 * DAY_MS;
        h.add(entry(now - 40 * DAY_MS, "régi")).1.unwrap();
        h.add(Entry { starred: true, ..entry(now - 40 * DAY_MS, "fontos") }).1.unwrap();
        h.add(entry(now, "mai")).1.unwrap();
        h.prune(0, now).unwrap();
        assert_eq!(h.entries().len(), 3);
        h.prune(30, now).unwrap();
        let left: Vec<_> = h.entries().iter().map(|e| e.text.as_str()).collect();
        assert_eq!(left, ["fontos", "mai"]);
    }

    #[test]
    fn damaged_line_is_skipped_and_backed_up() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.jsonl");
        std::fs::write(&path, "{\"id\":1,\"text\":\"jó\"}\n{\"id\":2,\"te").unwrap();
        let mut h = History::load(path.clone()).unwrap();
        assert_eq!(h.entries().len(), 1);
        h.add(entry(1, "új")).1.unwrap();
        assert_eq!(History::load(path.clone()).unwrap().entries().len(), 2);
        assert!(path.with_extension("jsonl.bad").exists());
    }

    #[test]
    fn stats_add_up_by_hour() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stats.json");
        let mut s = Stats::load(path.clone());
        s.add(&entry(HOUR_MS + 1, "két szó")).unwrap();
        s.add(&entry(HOUR_MS + 2, "még három szó")).unwrap();
        s.add(&entry(3 * HOUR_MS, "egy")).unwrap();
        let hours = Stats::load(path).hours();
        assert_eq!(hours.len(), 2);
        assert_eq!(hours[0], Hour { hour: 1, words: 5, audio_ms: 2000, count: 2 });
    }
}
