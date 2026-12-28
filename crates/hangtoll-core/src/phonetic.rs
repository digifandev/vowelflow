//! Magyar kiejtés: betűkből hangok, és hangsorok hasonlósága.

/// Egy hang és az első betűjének helye az eredeti szóban (karakterben).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    pub sound: u8,
    pub start: usize,
    /// Hosszú mássalhangzó: „fészbukkal”.
    pub long: bool,
}

/// A többjegyű hangok jele: S=s, s=sz, Z=zs, C=cs, J=dzs, D=dz, G=gy, N=ny, T=ty, A=á, E=é.
/// A magánhangzók közül csak az a/á és az e/é marad külön: a többinél csak a hossz tér el (O=ö, U=ü).
const LETTERS: &[(&str, &str)] = &[
    ("ddzs", "J"), ("dzs", "J"), ("tsz", "c"), ("dsz", "c"), ("ssz", "s"), ("ccs", "C"), ("ggy", "G"),
    ("nny", "N"), ("tty", "T"), ("zzs", "Z"), ("lly", "j"), ("tch", "C"),
    ("cs", "C"), ("dz", "D"), ("gy", "G"), ("ly", "j"), ("ny", "N"), ("sz", "s"), ("ty", "T"), ("zs", "Z"),
    ("cz", "c"), ("ts", "C"), ("ds", "C"), ("tj", "T"), ("dj", "G"), ("nj", "N"), ("ck", "k"), ("sh", "S"),
    ("ch", "h"), ("ph", "f"), ("th", "t"),
    ("s", "S"), ("á", "A"), ("é", "E"), ("í", "i"), ("ó", "o"), ("ö", "O"), ("ő", "O"), ("ú", "u"), ("ü", "U"), ("ű", "U"),
    ("w", "v"), ("q", "k"), ("x", "ks"), ("y", "i"),
];

const VOICED: [(u8, u8); 8] =
    [(b'b', b'p'), (b'd', b't'), (b'g', b'k'), (b'z', b's'), (b'Z', b'S'), (b'G', b'T'), (b'D', b'c'), (b'J', b'C')];

fn vowel(c: u8) -> bool {
    matches!(c, b'a' | b'A' | b'e' | b'E' | b'i' | b'o' | b'O' | b'u' | b'U')
}

pub fn sounds(word: &str) -> Vec<Sound> {
    let chars: Vec<char> = word.to_lowercase().chars().collect();
    let mut out: Vec<Sound> = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let hit = LETTERS.iter().find(|(letters, _)| {
            let mut rest = chars[i..].iter();
            letters.chars().all(|l| rest.next() == Some(&l))
        });
        let (len, text) = match hit {
            Some((letters, sound)) => (letters.chars().count(), *sound),
            None if chars[i].is_alphanumeric() => (1, ""),
            None => {
                i += 1;
                continue;
            }
        };
        // Idegen ékezet vagy írás: nincs magyar hangja, de a szó hosszába számítson bele.
        let plain = [u8::try_from(chars[i]).unwrap_or(b'?')];
        let list = if text.is_empty() { &plain[..] } else { text.as_bytes() };
        // A kettőzött betűs többjegyű alakok („ggy”) hosszú hangot jelölnek.
        let doubled = len == 3 && chars[i] == chars[i + 1] || len == 4;
        for &sound in list {
            match out.last_mut() {
                Some(last) if last.sound == sound && !vowel(sound) => last.long = true,
                _ => out.push(Sound { sound, start: i, long: doubled }),
            }
        }
        i += len;
    }
    // Zöngésség szerinti hasonulás: „leárazták” és „leáraszták” ugyanúgy hangzik.
    for i in (1..out.len()).rev() {
        let next = out[i].sound;
        let voiced = VOICED.iter().any(|(z, _)| *z == next);
        let voiceless = next == b'f' || next == b'h' || VOICED.iter().any(|(_, u)| *u == next);
        for (z, u) in VOICED {
            if voiced && out[i - 1].sound == u {
                out[i - 1].sound = z;
            } else if voiceless && out[i - 1].sound == z {
                out[i - 1].sound = u;
            }
        }
    }
    out
}

/// Két hang távolsága: 0 azonos, 1 teljesen más.
fn distance(a: u8, b: u8) -> f32 {
    if a == b {
        return 0.0;
    }
    const NEAR: &[(u8, u8, f32)] = &[
        (b'a', b'o', 0.4), (b'a', b'A', 0.5), (b'e', b'E', 0.4), (b'o', b'u', 0.4), (b'O', b'U', 0.4), (b'o', b'O', 0.5),
        (b'u', b'U', 0.5), (b'E', b'i', 0.4), (b'e', b'O', 0.5), (b'e', b'A', 0.6), (b's', b'S', 0.5), (b'c', b'C', 0.5),
        (b'z', b'Z', 0.5), (b'c', b's', 0.5), (b'C', b'S', 0.5), (b'J', b'Z', 0.5), (b'm', b'n', 0.4), (b'N', b'n', 0.3),
        (b'C', b'T', 0.5), (b'G', b'J', 0.5), (b'T', b't', 0.5), (b'G', b'd', 0.5), (b'C', b'h', 0.5), (b'j', b'l', 0.6), (b'i', b'j', 0.3),
    ];
    for (x, y) in VOICED {
        if (a, b) == (x, y) || (a, b) == (y, x) {
            return 0.3;
        }
    }
    let near = NEAR.iter().find(|(x, y, _)| (a, b) == (*x, *y) || (a, b) == (*y, *x));
    near.map_or(if vowel(a) && vowel(b) { 0.8 } else { 1.0 }, |n| n.2)
}

fn gap(c: u8) -> f32 {
    if vowel(c) || matches!(c, b'h' | b'j' | b'l') { 0.7 } else { 1.0 }
}

/// A `pattern` távolsága a `heard` minden kezdőszeletétől: az `i`. elem az első `i` hanghoz tartozik.
pub fn prefix_distances(pattern: &[u8], heard: &[u8]) -> Vec<f32> {
    let mut row: Vec<f32> = vec![0.0];
    for h in heard {
        row.push(row[row.len() - 1] + gap(*h));
    }
    for p in pattern {
        let mut diagonal = row[0];
        row[0] += gap(*p);
        for (i, h) in heard.iter().enumerate() {
            let best = (diagonal + distance(*p, *h)).min(row[i + 1] + gap(*p)).min(row[i] + gap(*h));
            diagonal = std::mem::replace(&mut row[i + 1], best);
        }
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spoken(word: &str) -> String {
        sounds(word).iter().map(|s| s.sound as char).collect()
    }

    #[test]
    fn same_sound_same_key() {
        for (a, b) in [("leárazták", "leáraszták"), ("játszik", "jácik"), ("hagyja", "haggya"), ("folyó", "fojó")] {
            let (a, b) = (spoken(a), spoken(b));
            let (x, y): (&[u8], &[u8]) = (a.as_bytes(), b.as_bytes());
            assert!(*prefix_distances(x, y).last().unwrap() <= 0.7, "{a} {b}");
        }
        assert_eq!(spoken("leárazták"), spoken("leáraszták"));
        assert_ne!(spoken("kar"), spoken("kár"));
    }
}
