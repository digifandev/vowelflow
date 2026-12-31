//! A kiejtés szerint leírt szavak javítása: „jutyúbra” → „YouTube-ra”.
//!
//! A felismerő a ritkább idegen szavakat gyakran úgy írja le, ahogy hallja. A hangzás ilyenkor
//! megvan, csak az íráskép rossz, ezért hangok szerint keresünk a szótárakban. Létező magyar
//! szóhoz csak akkor nyúlunk, ha a szótár külön engedi.

use crate::phonetic::{prefix_distances, sounds, Sound};
use crate::settings::DictionaryEntry;
use crate::stt::Word;

const PRONUNCIATIONS: &str = include_str!("../data/kiejtes.txt");
/// Ábécérendben, soronként egy szó és utána a gyakorisága 0 és 9 között. Ha a szó csak
/// tulajdonnévként helyes, a szám helyett betű áll: a = 0, j = 9.
const WORDS: &str = include_str!("../data/szavak.txt");

/// Ennél gyakoribb szót nem tekintünk félrehallásnak.
const COMMON: u8 = 2;
/// E fölötti bizonyosságnál csak azonos hangzásra cserélünk.
const SURE: f32 = 0.7;

const SUFFIXES: &[&str] = &[
    "a", "e", "i", "ja", "je", "k", "ok", "ek", "ök", "ak", "t", "ot", "et", "öt", "at", "n", "on", "en", "ön", "ra",
    "re", "ba", "be", "ban", "ben", "ból", "ből", "ról", "ről", "tól", "től", "hoz", "hez", "höz", "nál", "nél", "nak",
    "nek", "val", "vel", "al", "el", "ig", "ért", "ként", "s", "os", "es", "ös", "as", "m", "om", "em", "öm", "am", "d",
    "od", "ed", "öd", "ad", "unk", "ünk", "nk", "tok", "tek", "uk", "ük", "juk", "jük", "ai", "ei", "jai", "jei", "i",
    "aim", "eim", "jaim", "jeim", "ul", "ül", "é", "á", "ozik", "ezik", "ol", "zz", "ni",
];

/// Igei és képzett végződések, amelyek idegen szó után nem állnak.
const VERB_SUFFIXES: &[&str] = &[
    "ó", "ő", "ás", "és", "va", "ve", "ni", "tam", "tem", "tad", "ted", "ta", "te", "tuk", "tük", "ták", "ték", "tak",
    "tek", "ott", "ett", "ött", "tt", "hat", "het", "ná", "né", "nák", "nék", "ítás", "ítés", "ság", "ség", "beli",
    "ója", "ője", "ását", "ését", "ása", "ése", "ható", "hető", "atlan", "etlen", "talan", "telen", "bb", "abb", "ebb",
];

struct Entry {
    written: String,
    hyphen: bool,
    forced: bool,
    /// Rövid szónál a betűknek is egyezniük kell, különben „Timi” is „team” lenne.
    literal: Option<String>,
    spoken: Vec<u8>,
    /// A kiejtett alak szavainak száma.
    words: usize,
    context: Vec<String>,
}

pub struct Corrector {
    entries: Vec<Entry>,
    /// A felhasználó saját szótára; ez az erősebb.
    own: Vec<Entry>,
    index: Option<Index>,
}

/// A szólista szavainak hangzása egymás után, a lista sorrendjében.
struct Index {
    sounds: Vec<u8>,
    ends: Vec<u32>,
}

impl Index {
    fn new() -> Self {
        let mut index = Self { sounds: Vec::new(), ends: Vec::new() };
        for line in WORDS.lines() {
            index.sounds.extend(sounds(&line[..line.len() - 1]).iter().map(|s| s.sound));
            index.ends.push(index.sounds.len() as u32);
        }
        index
    }

    /// Nem létező szó helyett a legközelebbi hangzású, lehetőleg gyakori magyar szó.
    fn respell(&self, word: &Word, lower: &str) -> Option<String> {
        let heard: Vec<u8> = sounds(lower).iter().map(|s| s.sound).collect();
        if heard.len() < 4 {
            return None;
        }
        let known = plausible(lower);
        let allowed = if word.confidence < SURE && !known { (heard.len() as f32 * 0.12).min(1.0) } else { 0.0 };
        let mut best: Option<(f32, &str)> = None;
        let mut start = 0;
        for (line, end) in WORDS.lines().zip(&self.ends) {
            let spoken = &self.sounds[start..*end as usize];
            start = *end as usize;
            if spoken.len().abs_diff(heard.len()) > 1
                // A szóvégi hang ragot jelöl, ahhoz nem nyúlunk: „attrakciók” ne legyen „attrakciót”.
                || spoken.last() != heard.last()
            {
                continue;
            }
            let cost = prefix_distances(spoken, &heard)[heard.len()];
            if cost > allowed + 0.01 {
                continue;
            }
            let (candidate, count) = line.split_at(line.len() - 1);
            let count = grade(count.as_bytes()[0]);
            // Magabiztosan hallott vagy szabályos szót csak jóval gyakoribb hangzótársra: „látad” → „láttad”.
            if (known || word.confidence >= SURE) && count <= COMMON {
                continue;
            }
            let score = cost - 0.05 * f32::from(count);
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, candidate));
            }
        }
        best.map(|b| b.1.to_owned())
    }
}

/// Nagybetűk sorára végződő név: PDF, ChatGPT.
fn acronym(name: &str) -> bool {
    name.chars().rev().take_while(|c| c.is_uppercase()).count() > 1
}

/// A szótárban nem szereplő mozaikszó és csupa nagybetűs név: „NAVhoz” → „NAV-hoz”.
fn acronym_suffix(text: &str) -> Option<String> {
    let at = text.find(|c: char| !c.is_uppercase())?;
    let (name, suffix) = text.split_at(at);
    (acronym(name) && suffix.chars().all(char::is_lowercase) && is_suffix(suffix)).then(|| format!("{name}-{suffix}"))
}

/// Az idegen szó utáni rag gyakori elhallásai.
fn clean_suffix(suffix: &str, hyphen: bool) -> &str {
    const CASES: [&str; 22] = [
        "ban", "ben", "ba", "be", "ból", "ből", "ra", "re", "ról", "ről", "tól", "től", "hoz", "hez", "höz", "nál",
        "nél", "nak", "nek", "val", "vel", "ként",
    ];
    match suffix {
        "osz" => "os",
        "esz" => "es",
        "ösz" => "ös",
        // „Chrome-eban”: a néma „e” a raghoz került.
        _ => match suffix.strip_prefix('e') {
            Some(rest) if hyphen && CASES.contains(&rest) => rest,
            _ => suffix,
        },
    }
}

impl Entry {
    fn new(written: &str, form: &str, context: Vec<String>) -> Self {
        let spoken: Vec<u8> = sounds(form).iter().map(|s| s.sound).collect();
        Self {
            written: written.trim_start_matches('!').trim_end_matches('-').to_owned(),
            // Mozaikszóhoz is kötőjel kell: PDF-et.
            hyphen: written.ends_with('-') || acronym(written),
            forced: written.starts_with('!'),
            literal: (spoken.len() < 4).then(|| form.to_owned()),
            spoken,
            words: form.split(' ').count(),
            context,
        }
    }
}

impl Default for Corrector {
    fn default() -> Self {
        let mut entries = Vec::new();
        for line in PRONUNCIATIONS.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (written, rest) = line.split_once('=').expect("hibás kiejtési szótár");
            let (spoken, context) = rest.split_once('?').unwrap_or((rest, ""));
            let written = written.trim();
            let list = |s: &str| -> Vec<String> {
                s.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect()
            };
            for form in list(spoken) {
                entries.push(Entry::new(written, &form, list(context)));
            }
        }
        Self { entries, own: Vec::new(), index: None }
    }
}

fn grade(mark: u8) -> u8 {
    if mark.is_ascii_digit() { mark - b'0' } else { mark - b'a' }
}

/// A szó gyakorisága a magyar szólistában.
fn frequency(word: &str) -> Option<u8> {
    mark(word).map(grade)
}

pub(crate) enum Known {
    /// Kisbetűvel is helyes szó.
    Word,
    /// Csak tulajdonnévként helyes.
    Name,
    No,
}

pub(crate) fn known(lower: &str) -> Known {
    match mark(lower) {
        Some(m) if m.is_ascii_digit() => Known::Word,
        Some(_) => Known::Name,
        None => Known::No,
    }
}

/// A szó jele a szólistában.
fn mark(word: &str) -> Option<u8> {
    let bytes = WORDS.as_bytes();
    let (mut low, mut high) = (0, bytes.len());
    while low < high {
        let middle = (low + high) / 2;
        let start = bytes[..middle].iter().rposition(|b| *b == b'\n').map_or(0, |p| p + 1);
        let end = start + bytes[start..].iter().position(|b| *b == b'\n')?;
        match bytes[start..end - 1].cmp(word.as_bytes()) {
            std::cmp::Ordering::Equal => return Some(bytes[end - 1]),
            std::cmp::Ordering::Less => low = end + 1,
            std::cmp::Ordering::Greater => high = start,
        }
    }
    None
}

fn is_suffix(rest: &str) -> bool {
    rest.is_empty()
        || SUFFIXES.iter().any(|a| {
            rest.strip_prefix(a).is_some_and(|r| {
                r.is_empty() || SUFFIXES.iter().any(|b| r.strip_prefix(b).is_some_and(|r| r.is_empty() || SUFFIXES.contains(&r)))
            })
        })
}

/// Létező szó, vagy létezőkből szabályosan összerakható.
fn plausible(word: &str) -> bool {
    if word.chars().count() < 3 || word.chars().any(|c| !c.is_alphabetic()) || frequency(word).is_some() {
        return true;
    }
    // „pilótáknak”: a tővégi a/e a rag előtt megnyúlik.
    let stem = |a: &str| {
        let short = a.strip_suffix('á').map(|s| format!("{s}a")).or_else(|| a.strip_suffix('é').map(|s| format!("{s}e")));
        frequency(a).max(short.and_then(|s| frequency(&s))).is_some_and(|f| f >= COMMON)
    };
    word.char_indices().enumerate().skip(3).any(|(n, (i, _))| {
        let (a, b) = word.split_at(i);
        stem(a)
            && (is_suffix(b)
                || VERB_SUFFIXES.iter().any(|v| b.strip_prefix(v).is_some_and(is_suffix)) || n > 3 && b.chars().count() > 3 && frequency(b).is_some_and(|f| f >= COMMON))
    })
}

/// Más nyelvű szöveg: ott a magyar kiejtési szabályok csak rontanának.
fn foreign(lower: &[String]) -> bool {
    const MARKERS: [&str; 20] = [
        "the", "and", "you", "of", "to", "this", "that", "with", "for", "are", "und", "der", "das", "ist", "ich",
        "nicht", "les", "est", "que", "una",
    ];
    lower.iter().filter(|w| MARKERS.contains(&w.as_str())).count() * 6 > lower.len()
}

fn is_edge(c: char) -> bool {
    !c.is_alphanumeric()
}

/// A szó a körülötte lévő írásjelek nélkül.
pub(crate) fn core(text: &str) -> &str {
    text.trim_matches(is_edge)
}

struct Match {
    cost: f32,
    count: usize,
    /// Hány hangot fed le a szótári szó a rag nélkül; egyezésnél a hosszabb nyer.
    covered: usize,
    text: String,
}

impl Corrector {
    /// A szavak hangzásának kiszámítása; érdemes a felvétel alatt, előre elvégezni.
    pub fn prepare(&mut self) {
        self.index.get_or_insert_with(Index::new);
    }

    /// A nagyobb táblák elengedése tétlenség után.
    pub fn unload(&mut self) {
        self.index = None;
    }

    /// A saját szótár szavait is hangzás szerint, ragozva keressük.
    pub fn set_dictionary(&mut self, dictionary: &[DictionaryEntry]) {
        self.own = dictionary
            .iter()
            .filter(|d| !d.from.trim().is_empty() && !d.to.trim().is_empty())
            .map(|d| Entry::new(d.to.trim(), &d.from.trim().to_lowercase(), Vec::new()))
            .collect();
    }

    pub fn correct(&mut self, words: &[Word]) -> String {
        let lower: Vec<String> = words.iter().map(|w| core(&w.text).to_lowercase()).collect();
        if foreign(&lower) {
            return crate::stt::join(words);
        }
        let mut out: Vec<String> = Vec::with_capacity(words.len());
        let mut i = 0;
        while i < words.len() {
            let sentence_start = i == 0 || words[i - 1].text.ends_with(['.', '!', '?']);
            // „A Chat GPT”: ha a következő szótól pontosabban illik, a névelő nem része.
            let phrase = self.phrase(words, &lower, i);
            let found = if phrase.is_some() { None } else { self.lookup(words, &lower, i) };
            let found = found.filter(|m| {
                m.cost < 0.01
                    || (i + 1..i + m.count).all(|k| self.lookup(words, &lower, k).is_none_or(|n| n.cost >= m.cost))
            });
            let (count, text) = match (phrase, found) {
                (Some((count, text)), _) => (count, Some(text)),
                (_, Some(m)) => (m.count, Some(m.text)),
                _ => (1, imperative(&lower, i, sentence_start).or_else(|| self.hyphenate(core(&words[i].text), &lower[i])).or_else(|| self.respell(&words[i], &lower[i]))),
            };
            let (first, last) = (&words[i].text, &words[i + count - 1].text);
            match text {
                Some(text) => {
                    let capital = core(first).starts_with(char::is_uppercase)
                        && (sentence_start || frequency(&lower[i]).is_none() && count == 1 && !is_entry(self, &text));
                    let text = if capital { capitalize(&text) } else { text };
                    let head = &first[..first.len() - first.trim_start_matches(is_edge).len()];
                    let tail = &last[last.trim_end_matches(is_edge).len()..];
                    out.push(format!("{head}{text}{tail}"));
                }
                None => out.push(first.clone()),
            }
            i += count;
        }
        crate::names::capitalize_names(&out.join(" "))
    }

    fn spelled(&self, lower: &str) -> bool {
        self.entries.iter().any(|e| e.context.is_empty() && e.spelled(lower))
    }

    fn respell(&mut self, word: &Word, lower: &str) -> Option<String> {
        if frequency(lower).is_some() || self.spelled(lower) || lower.chars().any(|c| !c.is_alphabetic()) {
            return None;
        }
        self.index.get_or_insert_with(Index::new).respell(word, lower)
    }

    /// Jól felismert idegen szó, rosszul kapcsolt raggal: „YouTubera”, „Minecraft-ot”.
    fn hyphenate(&self, text: &str, lower: &str) -> Option<String> {
        let own = self.own.iter().filter(|e| e.written.starts_with(char::is_uppercase));
        let known = own.chain(&self.entries).find_map(|e| {
            let written = e.written.to_lowercase();
            let long = (!e.hyphen).then(|| lengthened(&written)).flatten();
            let rest = lower.strip_prefix(&written).or_else(|| lower.strip_prefix(long.as_ref()?))?;
            let suffix = clean_suffix(rest.trim_start_matches('-'), e.hyphen);
            // „Fortniteal” → „Fortnite-tal”: a rag eleje a néma „e” előtti mássalhangzóhoz hasonul.
            let consonant = e.written.trim_end_matches('e').chars().next_back().filter(|c| c.is_lowercase());
            // „Excel-lel”: a hasonult betű már ott van.
            let suffix = consonant
                .and_then(|c| suffix.strip_prefix(c))
                .filter(|r| matches!(*r, "al" | "el"))
                .unwrap_or(suffix);
            let name = e.written.starts_with(char::is_uppercase) && e.context.is_empty() && !e.forced;
            let common = frequency(lower).is_some_and(|f| f >= COMMON);
            if !is_suffix(suffix) || common && !(name && suffix.is_empty()) {
                return None;
            }
            let double = consonant.filter(|c| !"aáeéiíoóöőuúüű".contains(*c) && matches!(suffix, "al" | "el"));
            // „Tescoban” → „Tescóban”; a rövid „e” lehet néma is, azt csak megtartjuk nyúltan.
            let stretch = !matches!(suffix, "" | "i" | "ként") && (!written.ends_with('e') || !lower.starts_with(&written));
            let stem = if stretch && !e.hyphen { lengthened(&e.written) } else { None };
            // Hosszú mássalhangzóra végződő névnél is kötőjel kell: „WhatsApp-pal”.
            let suffix = double.map(String::from).unwrap_or_default() + suffix;
            let hyphen = !suffix.is_empty() && (e.hyphen || tripled(&e.written, &suffix));
            let right = format!("{}{}{suffix}", stem.as_ref().unwrap_or(&e.written), if hyphen { "-" } else { "" });
            Some(right)
        });
        known.or_else(|| acronym_suffix(text)).filter(|right| right != text)
    }

    /// Több szóból álló, jól felismert név: „Google drivera” → „Google Drive-ra”.
    fn phrase(&self, words: &[Word], lower: &[String], i: usize) -> Option<(usize, String)> {
        self.own.iter().chain(&self.entries).filter(|e| e.context.is_empty() && !e.forced).find_map(|e| {
            let count = e.written.split(' ').count();
            if count < 2 || i + count > words.len() || words[i..i + count - 1].iter().any(|w| w.text.ends_with(is_edge)) {
                return None;
            }
            let text = lower[i..i + count].join(" ");
            if !text.starts_with(&e.written.to_lowercase()) {
                return None;
            }
            let original = words[i..i + count].iter().map(|w| core(&w.text)).collect::<Vec<_>>().join(" ");
            self.hyphenate(&original, &text).map(|right| (count, right))
        })
    }

    /// A legjobban illő szótári szó az `i`. helytől kezdődő egy–négy szóra.
    fn lookup(&self, words: &[Word], lower: &[String], i: usize) -> Option<Match> {
        // Eleve jól leírt idegen szó: csak egy pontosan illő kifejezés része lehet („Chat GPT”).
        let right = self.spelled(&lower[i]);
        let mut best: Option<Match> = None;
        for count in 1 + usize::from(right)..=4.min(words.len() - i) {
            let window = &words[i..i + count];
            // Írásjelen át nem vonunk össze szavakat.
            if window[..count - 1].iter().any(|w| w.text.ends_with(is_edge)) {
                break;
            }
            let heard = lower[i..i + count].concat();
            let sounds = sounds(&heard);
            if sounds.len() < 3 {
                continue;
            }
            // Az utolsó szó előtti betűk: a szótári szónak ezen túl kell érnie.
            let prior: usize = lower[i..i + count - 1].iter().map(|w| w.chars().count()).sum();
            let common = lower[i..i + count].iter().all(|w| frequency(w).is_some_and(|f| f >= COMMON));
            let unsure = window.iter().any(|w| w.confidence < SURE);
            let strange = !lower[i..i + count].iter().all(|w| plausible(w));
            let unknown = lower[i..i + count].iter().all(|w| frequency(w).is_none());
            for entry in self.own.iter().chain(&self.entries) {
                if common && !entry.forced && entry.context.is_empty() || entry.words.abs_diff(count) > 1 {
                    continue;
                }
                let allowed = if entry.forced && !unknown || !entry.context.is_empty() || entry.spoken.len() < 4 || !strange || right || count > 1 && matches!(lower[i].as_str(), "a" | "az" | "egy" | "és" | "is") {
                    0.0
                } else if !unsure {
                    // Nem létező szó: hiába magabiztos a felismerő, valamit félreírt.
                    (entry.spoken.len() as f32 * 0.12).min(1.0)
                } else {
                    (entry.spoken.len() as f32 * 0.2).min(1.6)
                };
                let Some(m) = entry.matches(&heard, &sounds, prior, count, allowed) else { continue };
                let in_context = entry.context.is_empty()
                    || lower.iter().enumerate().any(|(k, w)| {
                        !(i..i + count).contains(&k) && entry.context.iter().any(|c| w.starts_with(c.as_str()))
                    });
                if in_context && best.as_ref().is_none_or(|b| (m.cost, b.count, b.covered) < (b.cost, m.count, m.covered)) {
                    best = Some(m);
                }
            }
        }
        best
    }
}

/// A tővégi a, e, o a rag előtt megnyúlik.
fn lengthened(name: &str) -> Option<String> {
    let last = match name.chars().last()? {
        'a' => 'á',
        'e' => 'é',
        'o' => 'ó',
        _ => return None,
    };
    Some(format!("{}{last}", &name[..name.len() - 1]))
}

/// Tulajdonnév, amelynek kettőzött végéhez még egy ugyanolyan betű járulna.
fn tripled(name: &str, suffix: &str) -> bool {
    let mut end = name.chars().rev();
    let last = end.next();
    name.starts_with(char::is_uppercase) && last == end.next() && last == suffix.chars().next()
}

fn is_entry(corrector: &Corrector, text: &str) -> bool {
    corrector.entries.iter().any(|e| text.starts_with(&e.written))
}

impl Entry {
    /// Betű szerint ez a szó-e, esetleg raggal.
    fn spelled(&self, lower: &str) -> bool {
        !self.written.contains(' ')
            && self.written.chars().count() > 3
            && lower.strip_prefix(&self.written.to_lowercase()).is_some_and(|r| is_suffix(r.trim_start_matches('-')))
    }

    fn matches(&self, heard: &str, sounds: &[Sound], prior: usize, count: usize, allowed: f32) -> Option<Match> {
        if sounds.len() + 2 < self.spoken.len() || self.literal.as_ref().is_some_and(|l| !heard.starts_with(l)) {
            return None;
        }
        let plain: Vec<u8> = sounds.iter().map(|s| s.sound).collect();
        let costs = prefix_distances(&self.spoken, &plain);
        let letters: Vec<char> = heard.chars().collect();
        let mut best: Option<Match> = None;
        for (end, cost) in costs.iter().enumerate().skip(2) {
            // A tővégi a/e megnyúlása („pizzát”) nem eltérés.
            let last = sounds[end - 1];
            let stretched = !self.hyphen
                && end < sounds.len()
                && matches!((self.spoken.last(), last.sound), (Some(b'a'), b'A') | (Some(b'e'), b'E'));
            let cost = if stretched { cost - 0.5 } else { *cost };
            if cost > allowed + 0.01 || best.as_ref().is_some_and(|b| b.cost <= cost) {
                continue;
            }
            let rest = sounds.get(end).map_or(letters.len(), |s| s.start);
            let suffix: String = letters[rest..].iter().filter(|c| c.is_alphabetic()).collect();
            let suffix = clean_suffix(&suffix, self.hyphen).to_owned();
            // „blutúzhangszóró”: két szó egybeolvadva.
            let merged = end >= 5 && suffix.chars().count() > 4 && frequency(&suffix).is_some_and(|f| f >= 1);
            if rest <= prior || !merged && !is_suffix(&suffix) {
                continue;
            }
            if merged {
                best = Some(Match { cost, count, covered: end, text: format!("{} {suffix}", self.written) });
                continue;
            }
            // „fészbukkal”: a -val/-vel a tő utolsó mássalhangzójához hasonult.
            // Önálló „-al” rag nincs, tehát rövidnek hallva is ez az.
            let assimilated = !b"aAeEioOuU".contains(&last.sound)
                && (matches!(suffix.as_str(), "al" | "el")
                    || last.long && (suffix.starts_with("al") || suffix.starts_with("el")));
            let mut text = self.written.clone();
            if stretched {
                if let Some(long) = match text.pop() {
                    Some('a') => Some('á'),
                    Some('e') => Some('é'),
                    other => other,
                } {
                    text.push(long);
                }
            }
            if !self.hyphen && !matches!(suffix.as_str(), "" | "i" | "ként") && text.ends_with(['a', 'o']) {
                text = lengthened(&text).unwrap_or(text);
            }
            let double = assimilated && !self.hyphen && self.written.chars().last().is_some_and(|c| tripled(&self.written, &c.to_string()));
            if self.hyphen && !suffix.is_empty() || double {
                text.push('-');
            }
            if assimilated {
                text.extend(if self.hyphen { Some(letters[last.start]) } else { self.written.chars().last() });
            }
            text.push_str(&suffix);
            best = Some(Match { cost, count, covered: end, text });
        }
        best
    }
}

/// Felszólító alakok, amelyek ugyanúgy hangzanak: „Küld el” → „Küldd el”, „Tölts fel a” → „Töltsd fel a”.
fn imperative(lower: &[String], i: usize, sentence_start: bool) -> Option<String> {
    const VERBS: [&str; 9] = ["küld", "mond", "ad", "old", "hord", "kezd", "told", "áld", "fedd"];
    const PREVERBS: [&str; 18] = [
        "el", "meg", "be", "ki", "fel", "föl", "le", "át", "vissza", "rá", "hozzá", "össze", "oda", "ide", "tovább",
        "nekem", "neki", "nekik",
    ];
    let word = lower[i].as_str();
    let next = lower.get(i + 1)?.as_str();
    let preverb = PREVERBS.contains(&next);
    // Határozott tárgy: a névelő közvetlenül vagy az igekötő után jön.
    let object = if preverb { lower.get(i + 2).map_or("", |w| w.as_str()) } else { next };
    let definite = matches!(object, "a" | "az") && (word.ends_with("íts") || word.ends_with("ölts"));
    let right = format!("{word}d");
    (sentence_start && preverb && VERBS.contains(&word) || definite && frequency(&right).is_some()).then_some(right)
}

/// Mit érdemes megtanulni abból, hogy a felhasználó átírta a szöveget. Csak a hasonló hangzású
/// cseréket tanuljuk, és csak akkor, ha a félrehallott alak nem gyakori szó: különben a „volt”
/// egyszeri átírása minden későbbi „volt”-ot elrontana.
pub fn learn(before: &str, after: &str) -> Vec<DictionaryEntry> {
    let split = |s: &str| -> Vec<String> { s.split_whitespace().map(|w| core(w).to_owned()).filter(|w| !w.is_empty()).collect() };
    let (a, b) = (split(before), split(after));
    // Leghosszabb közös részsorozat: ami kimarad belőle, az változott.
    let mut common = vec![vec![0u16; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            common[i][j] =
                if a[i] == b[j] { common[i + 1][j + 1] + 1 } else { common[i + 1][j].max(common[i][j + 1]) };
        }
    }
    let mut learned: Vec<DictionaryEntry> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            (i, j) = (i + 1, j + 1);
            continue;
        }
        let (from, to) = (i, j);
        while i < a.len() && j < b.len() && a[i] != b[j] {
            if common[i + 1][j] >= common[i][j + 1] { i += 1 } else { j += 1 }
        }
        if i == a.len() || j == b.len() {
            (i, j) = (a.len(), b.len());
        }
        let (heard, right) = (&a[from..i], &b[to..j]);
        if heard.is_empty() || right.is_empty() || heard.len() > 4 || right.len() > 4 {
            continue;
        }
        let rare = heard.iter().any(|w| frequency(&w.to_lowercase()).is_none_or(|f| f < COMMON));
        let sound = |words: &[String]| -> Vec<u8> { sounds(&words.concat()).iter().map(|s| s.sound).collect() };
        let (x, y) = (sound(heard), sound(right));
        let similar = prefix_distances(&y, &x)[x.len()] <= x.len().max(y.len()) as f32 * 0.6;
        if rare && similar && x.len() > 2 {
            learned.push(DictionaryEntry { from: heard.join(" ").to_lowercase(), to: right.join(" ") });
        }
    }
    learned
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix(text: &str, confidence: f32) -> String {
        let words: Vec<Word> = text.split(' ').map(|w| Word { text: w.into(), confidence }).collect();
        Corrector::default().correct(&words)
    }

    #[test]
    fn word_list_is_sorted_and_searchable() {
        assert!(WORDS.lines().zip(WORDS.lines().skip(1)).all(|(a, b)| a[..a.len() - 1] < b[..b.len() - 1]));
        for word in [WORDS.lines().next().unwrap(), WORDS.lines().last().unwrap()] {
            assert!(frequency(&word[..word.len() - 1]).is_some());
        }
        assert!(frequency("facebook").is_some());
        assert_eq!(frequency("vaczeppon"), None);
    }

    #[test]
    fn foreign_words_with_suffixes() {
        for (heard, written) in [
            ("Küld el vaczeppon, léci.", "Küldd el WhatsAppon, légyszi."),
            ("Tedd fel a jutyúbra!", "Tedd fel a YouTube-ra!"),
            ("a fészbukkal", "a Facebookkal"),
            ("a gúgllel", "a Google-lel"),
            ("egy picát és egy kóka kólát kérek", "egy pizzát és egy Coca-Colát kérek"),
            ("töltsd fel a githábra", "töltsd fel a GitHubra"),
            ("A chat gpt segít.", "A ChatGPT segít."),
            ("egy blutúzhangszórót kérek", "egy Bluetooth hangszórót kérek"),
            ("a Youtubera tedd", "a YouTube-ra tedd"),
            ("a Gmailből a PDF-et", "a Gmailből a PDF-et"),
            ("egy pédéefet kérek", "egy PDF-et kérek"),
            ("a menedser kapucsinót kér", "a manager cappuccinót kér"),
            ("a Kosutrádióban", "a Kossuth rádióban"),
            ("a Fortniteal és a Facebookal", "a Fortnite-tal és a Facebookkal"),
            ("a Minecraft-ot", "a Minecraftot"),
            ("Nyisd meg a krómot", "Nyisd meg a Chrome-ot"),
        ] {
            assert_eq!(fix(heard, 0.9), written);
        }
    }

    #[test]
    fn suffixes_follow_the_written_form() {
        let mut wrong = Vec::new();
        for (heard, written) in [
            ("a ChatGPThez, a ChatGPTvel", "a ChatGPT-hez, a ChatGPT-vel"),
            ("a Bluetooth-osz eszköz", "a Bluetoothos eszköz"),
            ("a WhatsApp-on, a Whatsappra", "a WhatsAppon, a WhatsAppra"),
            ("a WhatsAppal, a WhatsApppal", "a WhatsApp-pal, a WhatsApp-pal"),
            ("Töltsd fel a Google Drivera.", "Töltsd fel a Google Drive-ra."),
            ("a google drive-ban, a Google Maps-en", "a Google Drive-ban, a Google Mapsen"),
            ("Nézd meg a Chromeban.", "Nézd meg a Chrome-ban."),
            ("a Canvá-val és a Tesco-ban", "a Canvával és a Tescóban"),
            ("a Teslaval, a Teslát, a Tesla", "a Teslával, a Teslát, a Tesla"),
            ("Nokiaként és nokiás", "Nokiaként és Nokiás"),
            ("a NAVhoz, az OTPben, a MÁVnál", "a NAV-hoz, az OTP-ben, a MÁV-nál"),
            ("a KFC-ben, az USA és a BKV", "a KFC-ben, az USA és a BKV"),
            ("a Starbucks-ban, az Excel-lel", "a Starbucksban, az Excellel"),
            ("a Dropbox-ból és a foodpandától", "a Dropboxból és a Foodpandától"),
            ("eladom a jó fogáson", "eladom a Jófogáson"),
        ] {
            let got = fix(heard, 0.95);
            if got != written {
                wrong.push((got, written));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        for text in ["Ez jó fogás volt.", "A DJ és a PhD kész.", "McDonald és MacBook", "ÉN mondtam."] {
            assert_eq!(fix(text, 0.95), text);
        }
        let mut own = Corrector::default();
        own.set_dictionary(&[DictionaryEntry { from: "zentiva".into(), to: "Zentiva".into() }]);
        let words = ["a", "zentiva-nál", "és", "a", "Zentivaval"].map(|w| Word { text: w.into(), confidence: 0.9 });
        assert_eq!(own.correct(&words), "a Zentivánál és a Zentivával");
    }

    #[test]
    fn real_words_are_left_alone() {
        for text in [
            "A króm fényes fém.",
            "Tegnap nem volt ott senki, de holnap lesz.",
            "A volt férjem kólát rendelt.",
            "Az ötvös gyűrűt készít.",
            "Finom a kuki.",
            "A pilótáknak és az elgázoló autósnak nem szerepelhettek képei.",
            "Rendeltem egy piros szárítót a boltból.",
            "A TikTok videó az Instagramon és a YouTube-on is megvan.",
            "A pornó, a sztori meg a poszt.",
        ] {
            assert_eq!(fix(text, 0.3), text);
        }
    }

    #[test]
    fn learns_misheard_words_only() {
        let pairs = |a: &str, b: &str| -> Vec<(String, String)> {
            learn(a, b).into_iter().map(|e| (e.from, e.to)).collect()
        };
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(pairs("Hívd fel Glutóz urat, kérlek!", "Hívd fel Glütosz urat, kérlek!"), [pair("glutóz", "Glütosz")]);
        assert_eq!(pairs("Hívd fel Döníz asszonyt", "Hívd fel Denise asszonyt"), [pair("döníz", "Denise")]);
        assert_eq!(pairs("a kuber netisz fut", "a Kubernetes fut"), [pair("kuber netisz", "Kubernetes")]);
        assert_eq!(pairs("Ő volt itt", "Ő van itt"), []);
        assert_eq!(pairs("Jó a glutóz", "Jó a teljesen más szöveg"), []);
        assert_eq!(pairs("Ugyanaz.", "Ugyanaz!"), []);
        assert_eq!(pairs("", "új szöveg"), []);
    }

    #[test]
    fn own_dictionary_wins_and_takes_suffixes() {
        let mut corrector = Corrector::default();
        corrector.set_dictionary(&[DictionaryEntry { from: "zsoltinéni".into(), to: "Zsoltinéni Kft.".into() },
            DictionaryEntry { from: "krisztofer".into(), to: "Christopher".into() }]);
        let word = |t: &str| Word { text: t.into(), confidence: 0.9 };
        assert_eq!(corrector.correct(&[word("Hívd"), word("Krisztofert!")]), "Hívd Christophert!");
    }

    #[test]
    fn homophones_and_near_misses() {
        assert_eq!(fix("fijatal", 0.3), "fiatal");
        assert_eq!(fix("a súródás", 0.5), "a súrlódás");
        assert_eq!(fix("Látad a képet?", 0.9), "Láttad a képet?");
        assert_eq!(fix("Tölts fel a képet!", 0.9), "Töltsd fel a képet!");
        assert_eq!(fix("Tölts fel egy képet!", 0.9), "Tölts fel egy képet!");
        assert_eq!(fix("üzenetett írok", 0.3), "üzenetet írok");
    }
}
