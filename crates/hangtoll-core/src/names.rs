//! Tulajdonnevek nagybetűvel, ragozva is: „budapesten” → „Budapesten”, de „budapesti” marad.
//!
//! A szólista megjelöli azokat az alakokat, amelyek kisbetűvel helytelenek; a ritkább neveket a
//! `data/nevek.txt` töveiből ismerjük fel. Mindkettőt a `tools/nevek.mjs` készíti.

use crate::correct::{core, known, Known};

/// Kisbetűs alakjuk szerinti sorrendben, soronként egy.
const NAMES: &str = include_str!("../data/nevek.txt");

const CASES: &[&str] = &[
    "t", "ot", "et", "öt", "at", "n", "on", "en", "ön", "ra", "re", "ba", "be", "ban", "ben", "ból", "ből", "ról",
    "ről", "tól", "től", "hoz", "hez", "höz", "nál", "nél", "nak", "nek", "val", "vel", "ig", "ért", "ék", "é",
];

/// Köznévként is létező vezetéknevek: csak keresztnév előtt nevek.
const SURNAMES: &str = " nagy kovács tóth szabó horváth varga kiss molnár németh farkas balogh papp lakatos takács \
    juhász mészáros oláh simon rácz fekete szilágyi török fehér balázs gál kis szűcs orsós kocsis fodor pintér szalai \
    sipos magyar lukács gulyás biró bíró király katona jakab bogdán balog boros fazekas kelemen antal somogyi váradi \
    fülöp orosz vincze veres hegedűs deák budai pap bálint pál illés szőke vörös fábián bognár barna lengyel bodnár \
    halász szántó vadász csonka kozma asztalos gulyas virág major sárközi faragó csizmadia pásztor dudás hajdu \
    hajdú ács szekeres kertész kántor sólyom erdős ";

const GIVEN: &str = " adél adrienn alex alexandra ákos ádám ági ágnes albert alíz andi andor andrás andrea anett anikó \
    anita anna annamária antal áron árpád attila balázs barbara bálint béla bea beáta bence benedek bernadett bertalan \
    botond boglárka csaba csilla dániel dani dávid dénes dezső dominik dóra dorina dorottya edina edit elemér emese \
    emma endre enikő erika ernő erzsébet eszter éva evelin ferenc feri fanni flóra gábor gabi gabriella gergely gergő \
    géza gréta györgy györgyi gyula hajnalka hanna helga henrietta henrik ibolya ildikó ilona imre irén istván iván \
    izabella jános janka jenő józsef józsi judit júlia julianna kálmán károly kata katalin kati katinka kinga klára \
    kornél kriszta krisztián krisztina lajos laci lászló laura levente lilla lili luca máté mária marianna márk márta \
    márton mátyás margit marcell melinda mihály miklós milán mónika nándor nikolett noémi nóra norbert olivér orsolya \
    otília ottó patrik pál péter peti petra piroska rebeka réka renáta richárd rita róbert roland rozália rudolf \
    sándor sára sarolta szabolcs szilárd szilvia tamás teréz tibor tímea tivadar tünde valéria vanda vera \
    veronika viktor viktória vilmos vince vivien zita zoltán zoli zsófi zsófia zsolt zsuzsa zsuzsanna ";

/// Többszavas földrajzi nevek eleje: csak név előtt nagybetűsek.
const PREFIXES: &str = " new san santa los las saint puerto rio buenos sri costa ";

fn listed(list: &str, word: &str) -> bool {
    !word.is_empty() && list.split_ascii_whitespace().any(|w| w == word)
}

fn stem(lower: &str) -> Option<&'static str> {
    let (mut low, mut high) = (0, NAMES.len());
    while low < high {
        let middle = (low + high) / 2;
        let start = NAMES.as_bytes()[..middle].iter().rposition(|b| *b == b'\n').map_or(0, |p| p + 1);
        let end = start + NAMES[start..].find('\n')?;
        match NAMES[start..end].trim_end().to_lowercase().as_str().cmp(lower) {
            std::cmp::Ordering::Equal => return Some(NAMES[start..end].trim_end()),
            std::cmp::Ordering::Less => low = end + 1,
            std::cmp::Ordering::Greater => high = start,
        }
    }
    None
}

fn is_case(rest: &str) -> bool {
    // A -val/-vel a tő végéhez hasonul: „Péterrel”, „Tamással”.
    let doubled = rest.strip_suffix("al").or_else(|| rest.strip_suffix("el")).is_some_and(|c| {
        (1..=3).contains(&c.chars().count()) && c.chars().all(|c| c.is_alphabetic() && !"aáeéiíoóöőuúüű".contains(c))
    });
    CASES.contains(&rest) || doubled
}

/// A szó töve és ragja, ha a tő megfelel. A rag előtt a szóvégi a/e/o megnyúlik: „Annát”.
fn inflected<T>(lower: &str, find: impl Fn(&str) -> Option<T>) -> Option<(T, usize)> {
    if let Some(found) = find(lower) {
        return Some((found, lower.len()));
    }
    lower.char_indices().skip(3).collect::<Vec<_>>().into_iter().rev().filter(|(i, _)| is_case(&lower[*i..])).find_map(|(i, _)| {
        let base = &lower[..i];
        let short = [('á', 'a'), ('é', 'e'), ('ó', 'o')]
            .into_iter()
            .find_map(|(long, short)| base.strip_suffix(long).map(|b| format!("{b}{short}")));
        find(base).or_else(|| short.and_then(|s| find(&s))).map(|f| (f, i))
    })
}

/// A kisbetűvel írt név helyes alakja.
fn proper(word: &str) -> Option<String> {
    // „google-ban”, „budapest-bécs”: a kötőjel előtti rész dönt.
    let head = word.split('-').next().unwrap_or(word);
    match known(head) {
        Known::Name => Some(upper(word)),
        Known::Word => None,
        Known::No => {
            let (stem, end) = inflected(head, stem)?;
            // A megnyúlt tővégi betűt a leírt alakból vesszük; a tő belső nagybetűit („McDonald”) a listából.
            let own: String = stem.chars().zip(word.chars()).map(|(s, w)| if s.is_uppercase() { s } else { w }).collect();
            Some(format!("{own}{}", word[..end].chars().skip(own.chars().count()).collect::<String>() + &word[end..]))
        }
    }
}

fn upper(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// Csak a csupa kisbetűs szavakhoz nyúlunk, a felismerő saját nagybetűi maradnak.
pub fn capitalize_names(text: &str) -> String {
    let tokens: Vec<&str> = text.split(' ').collect();
    let mut out: Vec<String> = Vec::with_capacity(tokens.len());
    for (i, token) in tokens.iter().enumerate() {
        let word = core(token);
        let plain = !word.is_empty() && word.chars().all(|c| c.is_lowercase() || c == '-');
        let next = tokens.get(i + 1).filter(|_| token.ends_with(char::is_alphanumeric)).map(|t| core(t).to_lowercase());
        let next = next.as_deref().unwrap_or("");
        let right = if !plain {
            None
        } else if listed(SURNAMES, word) && inflected(next, |s| listed(GIVEN, s).then_some(())).is_some()
            || listed(PREFIXES, word) && matches!(known(next), Known::Name)
        {
            Some(upper(word))
        } else {
            proper(word)
        };
        out.push(right.map_or_else(|| (*token).to_owned(), |r| token.replacen(word, &r, 1)));
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_sorted() {
        let lower: Vec<String> = NAMES.lines().map(str::to_lowercase).collect();
        assert!(lower.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(stem(&lower[0]).map(str::to_lowercase).as_ref(), lower.first());
        assert_eq!(stem(lower.last().unwrap()).map(str::to_lowercase).as_ref(), lower.last());
    }

    #[test]
    fn names_with_case_endings() {
        for (heard, right) in [
            ("tegnap budapesten voltam", "tegnap Budapesten voltam"),
            ("szólj péternek és annának", "szólj Péternek és Annának"),
            ("zsófival, máté meg balázs", "Zsófival, Máté meg Balázs"),
            ("nagy péterrel és szabó annával", "Nagy Péterrel és Szabó Annával"),
            ("asztalos márton vagyok", "Asztalos Márton vagyok"),
            ("magyarországon és németországban", "Magyarországon és Németországban"),
            ("kecskeméten, nyíregyházán át szegedre", "Kecskeméten, Nyíregyházán át Szegedre"),
            ("los angelesben és new yorkban", "Los Angelesben és New Yorkban"),
            ("pécsre, egerbe és győrbe, leventével", "Pécsre, Egerbe és Győrbe, Leventével"),
            ("a balatonnál, debrecenben", "a Balatonnál, Debrecenben"),
        ] {
            assert_eq!(capitalize_names(heard), right);
        }
    }

    #[test]
    fn common_words_stay_lowercase() {
        for text in [
            "a budapesti nagy szabó vett egy virágot",
            "annak a magyar embernek hétfőn januárban",
            "dehát ez a király kis kovács műhelye",
            "az angol és a német nyelv, a londoni és a párizsi járat",
            "a nagy, péntek esti buli",
            "holnap reggel hatkor kezdünk, addig pihenj",
            "láttam egy egeret a pécsi házban, az ibolya szilárd",
            "a mák, a rózsa, a dió meg a liliom",
            "küldd el a számlát, aztán hívd fel a futárt",
        ] {
            assert_eq!(capitalize_names(text), text);
        }
    }
}
