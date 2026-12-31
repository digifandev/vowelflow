use crate::correct::{core, known, Known};
use crate::phonetic::{prefix_distances, sounds};
use crate::settings::{DictionaryEntry, FormatMode, Profile, Snippet};
use crate::Result;

/// Szöveg-utófeldolgozó. Az Ollama-alapú változat is ezt fogja megvalósítani.
pub trait Formatter: Send {
    fn format(&mut self, text: &str, profile: &Profile) -> Result<String>;
}

/// Determinisztikus, modell nélküli formázó.
#[derive(Default)]
pub struct RuleFormatter;

impl Formatter for RuleFormatter {
    fn format(&mut self, text: &str, profile: &Profile) -> Result<String> {
        let opts = &profile.format;
        let mut out = if opts.enabled && opts.remove_fillers {
            remove_fillers(text, profile.language.as_deref())
        } else {
            text.trim().to_owned()
        };
        // A szótár kikapcsolt formázásnál is él: a nevek helyesírása nem stíluskérdés.
        for entry in &profile.dictionary {
            out = replace_phrase(&out, entry);
        }
        let hungarian = profile.language.as_deref().is_none_or(|l| l == "hu");
        if opts.enabled && opts.voice_commands && hungarian {
            out = voice_commands(&out, opts.mode != FormatMode::Code);
        }
        if opts.enabled {
            match opts.mode {
                FormatMode::Document => {
                    out = capitalize_sentences(&out);
                    if out.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '%' | ')' | '"' | '”')) {
                        out.push('.');
                    }
                }
                FormatMode::Chat => {
                    out = capitalize_sentences(&out);
                    if out.ends_with('.') && !out.ends_with("..") {
                        out.pop();
                    }
                }
                FormatMode::Code => {}
            }
        }
        for snippet in &profile.snippets {
            out = expand_snippet(&out, snippet);
        }
        Ok(out)
    }
}

fn is_filler(word: &str, language: Option<&str>) -> bool {
    let w = word.to_lowercase();
    let stretched = |first: char, rest: char| {
        let mut chars = w.chars();
        chars.next() == Some(first) && w.chars().count() > 1 && chars.all(|c| c == rest)
    };
    stretched('ö', 'ö')
        || stretched('h', 'm')
        || matches!(w.as_str(), "ööm" | "öhm" | "ühm")
        // Az „um” németül valódi szó, ezért csak angolnál töröljük.
        || (language == Some("en") && matches!(w.as_str(), "um" | "umm" | "uh" | "uhm"))
}

fn remove_fillers(text: &str, language: Option<&str>) -> String {
    let mut out = String::with_capacity(text.len());
    for token in text.split_whitespace() {
        let word = token.trim_matches(|c: char| !c.is_alphanumeric());
        if is_filler(word, language) {
            // A mondatzáró írásjel az előző szóhoz tartozik, ha ott még nincs.
            let end = token.chars().last().filter(|c| matches!(c, '.' | '?' | '!'));
            if let (Some(end), true) = (end, out.ends_with(|c: char| c.is_alphanumeric() || c == ',')) {
                if out.ends_with(',') {
                    out.pop();
                }
                out.push(end);
            }
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(token);
    }
    out
}

/// Teljes szavas, kis- és nagybetűtől független csere. Kötőjeles toldalék megmarad.
fn replace_phrase(text: &str, entry: &DictionaryEntry) -> String {
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let from: Vec<char> = entry.from.trim().chars().collect();
    if from.is_empty() {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let end = i + from.len();
        let hit = end <= chars.len()
            && chars[i..end].iter().zip(&from).all(|(a, b)| same(*a, *b))
            && (i == 0 || !chars[i - 1].is_alphanumeric())
            && chars.get(end).is_none_or(|c| !c.is_alphanumeric());
        if hit {
            out.push_str(&entry.to);
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// A sablon kimondott neve helyére a teljes szöveg kerül. A mondat végére tett pont
/// ilyenkor a sablon végére esne, ezért onnan elmarad.
fn expand_snippet(text: &str, snippet: &Snippet) -> String {
    let trigger: Vec<String> = snippet.trigger.split_whitespace().map(|w| core(w).to_lowercase()).collect();
    let name = trigger.join(" ");
    if name.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let space = rest.len() - rest.trim_start().len();
        out.push_str(&rest[..space]);
        rest = &rest[space..];
        // A név szavaival azonos számú szó, köztük írásjel nélkül.
        let end = rest.split_whitespace().nth(trigger.len() - 1).map(|w| w.as_ptr() as usize - rest.as_ptr() as usize + w.len());
        if let Some(end) = end {
            let window = &rest[..end];
            let heard = core(window);
            let words: Vec<&str> = heard.split_whitespace().collect();
            let joined = words.len() == trigger.len() && words.iter().all(|w| core(w) == *w);
            if joined && same_name(&name, &words.join(" ").to_lowercase()) {
                let at = heard.as_ptr() as usize - window.as_ptr() as usize;
                let tail = &window[at + heard.len()..];
                out.push_str(&window[..at]);
                out.push_str(&snippet.text);
                rest = &rest[end..];
                if !(rest.trim().is_empty() && tail.chars().all(|c| matches!(c, '.' | '!'))) {
                    out.push_str(tail);
                }
                continue;
            }
        }
        let word = rest.find(char::is_whitespace).unwrap_or(rest.len());
        out.push_str(&rest[..word]);
        rest = &rest[word..];
    }
    out
}

/// A sablon neve hangzás szerint is egyezhet: a „signo” sablont a „Szignó” is előhívja.
/// Két létező szót viszont nem keverünk össze.
fn same_name(name: &str, heard: &str) -> bool {
    if name == heard {
        return true;
    }
    let real = |s: &str| s.split(' ').all(|w| matches!(known(w), Known::Word));
    let list = |s: &str| -> Vec<u8> { sounds(s).iter().map(|s| s.sound).collect() };
    let (a, b) = (list(name), list(heard));
    let allowed = if a.len() < 5 { 0.0 } else { 0.5 };
    a.len() > 2 && !(real(name) && real(heard)) && prefix_distances(&a, &b)[b.len()] <= allowed + 0.01
}

/// Kimondott írásjelek és sortörések. A „pont” szándékosan hiányzik: magyarul túl
/// gyakori szó („pont jókor”), a mondatzáró pontot pedig a felismerő is kiteszi.
/// A felismerő hol egybe, hol külön írja őket, ezért mindkét alak szerepel.
const COMMANDS: &[(&str, &str)] = &[
    ("új bekezdés", "\n\n"),
    ("újbekezdés", "\n\n"),
    ("új sor", "\n"),
    ("újsor", "\n"),
    ("kérdőjel", "?"),
    ("kérdő jel", "?"),
    ("felkiáltójel", "!"),
    ("felkiáltó jel", "!"),
    ("kettőspont", ":"),
    ("kettős pont", ":"),
    ("pontosvessző", ";"),
    ("pontos vessző", ";"),
    ("vessző", ","),
    ("gondolatjel", " –"),
    ("gondolat jel", " –"),
];

fn voice_commands(text: &str, capitals: bool) -> String {
    let word = |t: &str| t.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let tokens: Vec<&str> = text.split(' ').filter(|t| !t.is_empty()).collect();
    let mut out = String::with_capacity(text.len());
    let mut sentence_start = false;
    let mut i = 0;
    while i < tokens.len() {
        let hit = COMMANDS.iter().find(|(name, _)| {
            name.split(' ').enumerate().all(|(k, part)| {
                // Írásjel a parancs két szava között már külön mondat.
                tokens.get(i + k).is_some_and(|t| word(t) == part)
                    && (k == 0 || tokens[i + k - 1].ends_with(char::is_alphanumeric))
            })
        });
        if let Some((name, mark)) = hit {
            i += name.split(' ').count();
            if !mark.starts_with('\n') {
                // A felismerő saját írásjele helyett a kimondott marad.
                out.truncate(out.trim_end_matches([',', '.', ';', ':', '?', '!']).len());
            }
            out.push_str(mark);
            sentence_start = !matches!(*mark, ":" | ";" | "," | " –");
            continue;
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push(' ');
        }
        if sentence_start && capitals {
            out.push_str(&capitalize(tokens[i]));
        } else {
            out.push_str(tokens[i]);
        }
        sentence_start = false;
        i += 1;
    }
    out
}

/// Minden mondat nagybetűvel kezdődik. Rövidítés és sorszám pontja nem zár mondatot.
fn capitalize_sentences(text: &str) -> String {
    const SHORT: &[&str] = &[
        "pl", "kb", "stb", "ill", "ún", "dr", "ifj", "id", "özv", "prof", "vö", "ua", "uo", "max", "min", "tel", "db",
        "ker", "szt", "ld", "lásd", "márc", "jan", "febr", "ápr", "jún", "júl", "aug", "szept", "okt", "nov", "dec",
    ];
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    for token in text.split_inclusive(char::is_whitespace) {
        let word = token.trim_matches(|c: char| !c.is_alphanumeric());
        // „iPhone”, „eBay”: a szó belső nagybetűje szándékos.
        if start && !word.chars().any(char::is_uppercase) {
            let at = token.len() - token.trim_start_matches(|c: char| !c.is_alphanumeric()).len();
            out.push_str(&token[..at]);
            out.push_str(&capitalize(&token[at..]));
        } else {
            out.push_str(token);
        }
        let end = token.trim_end().trim_end_matches(['"', '”', '’', '\'', ')', '»']);
        start = match end.chars().last() {
            _ if token.ends_with('\n') => true,
            Some('!' | '?') => true,
            Some('.') => {
                let lower = word.to_lowercase();
                !end.ends_with("..")
                    && word.chars().count() > 1
                    && !word.chars().all(|c| c.is_ascii_digit() || "IVXLC".contains(c))
                    && !SHORT.contains(&lower.as_str())
            }
            // Különálló írásjel („–”) nem kezd és nem szakít meg mondatot.
            _ => start && word.is_empty(),
        };
    }
    out
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(text: &str, edit: impl FnOnce(&mut Profile)) -> String {
        let mut p = Profile::default();
        edit(&mut p);
        RuleFormatter.format(text, &p).unwrap()
    }

    #[test]
    fn removes_fillers_but_not_real_words() {
        assert_eq!(fmt("öö, szóval hmm ez jó öööö.", |_| {}), "Szóval ez jó.");
        assert_eq!(fmt("ez öt ház, ő mondta", |_| {}), "Ez öt ház, ő mondta.");
        assert_eq!(fmt("um acht Uhr", |p| p.language = Some("de".into())), "Um acht Uhr.");
        assert_eq!(fmt("um hello", |p| p.language = Some("en".into())), "Hello.");
        assert_eq!(fmt("ööö", |_| {}), "");
    }

    #[test]
    fn modes() {
        assert_eq!(fmt("jó lesz.", |p| p.format.mode = FormatMode::Chat), "Jó lesz");
        assert_eq!(fmt("git status", |p| p.format.mode = FormatMode::Code), "git status");
        assert_eq!(fmt(" öö nyers ", |p| p.format.enabled = false), "öö nyers");
        assert_eq!(fmt("kész?", |_| {}), "Kész?");
    }

    #[test]
    fn dictionary_matches_whole_words_only() {
        let dict = |p: &mut Profile| {
            p.dictionary = vec![
                DictionaryEntry { from: "vé es kód".into(), to: "VS Code".into() },
                DictionaryEntry { from: "rust".into(), to: "Rust".into() },
                DictionaryEntry { from: " ".into(), to: "X".into() },
            ]
        };
        assert_eq!(fmt("a VÉ ES KÓD-ban rust, trust", dict), "A VS Code-ban Rust, trust.");
    }

    #[test]
    fn spoken_punctuation() {
        let on = |p: &mut Profile| p.format.voice_commands = true;
        assert_eq!(fmt("Szia Anna, új sor, holnap jössz kérdőjel", on), "Szia Anna,\nHolnap jössz?");
        assert_eq!(fmt("Első rész. Új bekezdés. második", on), "Első rész.\n\nMásodik.");
        assert_eq!(fmt("kell kettőspont tej vessző kenyér", on), "Kell: tej, kenyér.");
        assert_eq!(fmt("pont jókor, az új sorban", on), "Pont jókor, az új sorban.");
        assert_eq!(fmt("ez egész új. Sor került rá", on), "Ez egész új. Sor került rá.");
        // Így írja le a valódi felismerő.
        assert_eq!(fmt("Szia Anna, újsor! Holnap jössz kérdőjel!", on), "Szia Anna,\nHolnap jössz?");
        assert_eq!(fmt("tejet vessző, kenyeret és kávét felkiáltó jel.", on), "Tejet, kenyeret és kávét!");
        // Alapból és más nyelven semmi sem változik.
        assert_eq!(fmt("ez egy új sor", |_| {}), "Ez egy új sor.");
        assert_eq!(fmt("új sor", |p| { on(p); p.language = Some("en".into()) }), "Új sor.");
    }

    #[test]
    fn every_sentence_starts_with_a_capital() {
        let doc = |t: &str| fmt(t, |_| {});
        assert_eq!(doc("szia. hogy vagy? jól! örülök neki"), "Szia. Hogy vagy? Jól! Örülök neki.");
        assert_eq!(doc("a 8. osztály, pl. a dr. kovács, stb. itt van"), "A 8. osztály, pl. a dr. kovács, stb. itt van.");
        assert_eq!(doc("várj... mindjárt. „ez az.” iPhone kell"), "Várj... mindjárt. „Ez az.” iPhone kell.");
        assert_eq!(fmt("első sor\nmásodik sor", |p| p.format.remove_fillers = false), "Első sor\nMásodik sor.");
        assert_eq!(fmt("jó lesz. holnap megyek.", |p| p.format.mode = FormatMode::Chat), "Jó lesz. Holnap megyek");
        assert_eq!(fmt("git add. git push", |p| p.format.mode = FormatMode::Code), "git add. git push");
    }

    #[test]
    fn snippets_match_by_sound() {
        let expand = |trigger: &str, text: &str| {
            expand_snippet(text, &Snippet { trigger: trigger.into(), text: "Üdv,\nMárton".into() })
        };
        for heard in ["Szignó.", "Signó.", "szignó!", "signo", "Szignó"] {
            assert_eq!(expand("signo", heard), "Üdv,\nMárton", "{heard}");
        }
        assert_eq!(expand("signo", "Várom a választ. Signó."), "Várom a választ. Üdv,\nMárton");
        assert_eq!(expand("signo", "Ide szignó, oda nem."), "Ide Üdv,\nMárton, oda nem.");
        assert_eq!(expand("céges aláírás", "Kész.\nCéges aláírás."), "Kész.\nÜdv,\nMárton");
        for (trigger, text) in [
            ("signo", "A signal és a szigma más."),
            ("kor", "Ez a kór."),
            ("aláírásom", "Az aláírásod kell."),
            ("céges aláírás", "A céges, aláírás nélkül."),
            ("", "Szia."),
        ] {
            assert_eq!(expand(trigger, text), text);
        }
    }

    #[test]
    fn snippets_expand_without_stray_period() {
        let with = |p: &mut Profile| {
            p.snippets = vec![Snippet { trigger: "aláírásom".into(), text: "Üdv,\nMárton".into() }]
        };
        assert_eq!(fmt("Aláírásom.", with), "Üdv,\nMárton");
        assert_eq!(fmt("Várom a választ. aláírásom", with), "Várom a választ. Üdv,\nMárton");
        assert_eq!(fmt("az aláírásom után jön", with), "Az Üdv,\nMárton után jön.");
        assert_eq!(fmt("az aláírásomat kérte", with), "Az aláírásomat kérte.");
    }
}
