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
            out = voice_commands(&out, opts.mode == FormatMode::Document);
        }
        if opts.enabled {
            match opts.mode {
                FormatMode::Document => {
                    out = capitalize(&out);
                    if out.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '%' | ')' | '"' | '”')) {
                        out.push('.');
                    }
                }
                FormatMode::Chat => {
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
    let trigger = snippet.trigger.trim();
    let entry = DictionaryEntry { from: trigger.to_owned(), to: snippet.text.clone() };
    let bare = text.trim_end_matches('.');
    if !trigger.is_empty() && bare.to_lowercase().ends_with(&trigger.to_lowercase()) {
        let out = replace_phrase(bare, &entry);
        if out != bare {
            return out;
        }
    }
    replace_phrase(text, &entry)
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
        assert_eq!(fmt("jó lesz.", |p| p.format.mode = FormatMode::Chat), "jó lesz");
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
