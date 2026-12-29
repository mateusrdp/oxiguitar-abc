// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Keys: `K:Am`, `K:D mix`, `K:E exp ^g`.

use oxiguitar_model::{KeyMode, KeySignature};

use crate::pitch;

const MAJORS: [&str; 15] = [
    "Cb", "Gb", "Db", "Ab", "Eb", "Bb", "F", "C", "G", "D", "A", "E", "B", "F#", "C#",
];
const MINORS: [&str; 15] = [
    "Abm", "Ebm", "Bbm", "Fm", "Cm", "Gm", "Dm", "Am", "Em", "Bm", "F#m", "C#m", "G#m", "D#m",
    "A#m",
];

/// The modes by their first three letters, and how many sharps each has less
/// than the major key on the same note.
const MODES: [(&str, i8); 9] = [
    ("maj", 0),
    ("ion", 0),
    ("mix", 1),
    ("dor", 2),
    ("min", 3),
    ("aeo", 3),
    ("phr", 4),
    ("loc", 5),
    ("lyd", -1),
];

/// A key as notes are read in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Key {
    pub(crate) signature: KeySignature,
    /// Steps the text gives an accidental of their own, from C.
    changed: [Option<i8>; 7],
}

impl Key {
    pub(crate) fn new(signature: KeySignature) -> Key {
        Key {
            signature,
            changed: [None; 7],
        }
    }

    /// The accidental a step has in the key.
    pub(crate) fn alter(&self, step: usize) -> i8 {
        // Where each step stands in the order sharps are added, from F.
        const ORDER: [i8; 7] = [1, 3, 5, 0, 2, 4, 6];
        let fifths = self.signature.fifths;
        self.changed[step].unwrap_or(if fifths > ORDER[step] {
            1
        } else if fifths < 0 && 6 - ORDER[step] < -fifths {
            -1
        } else {
            0
        })
    }

    /// The key the words of a `K:` field name, and the words that are about
    /// something else; `None` where they name no key.
    pub(crate) fn read<'a>(words: &[&'a str]) -> (Option<Key>, Vec<&'a str>) {
        let Some((first, mut rest)) = words.split_first() else {
            return (None, Vec::new());
        };
        let mut key = match *first {
            "none" => Some(Key::default()),
            // The scale of the bagpipes, written with its two sharps or
            // without.
            "HP" | "Hp" => Some(Key::new(KeySignature {
                fifths: 2,
                mode: KeyMode::Major,
            })),
            word => tonic(word).map(|(tonic, mode)| {
                let mode = mode.or_else(|| {
                    let mode = rest.first().and_then(|w| mode_of(w))?;
                    rest = &rest[1..];
                    Some(mode)
                });
                if mode == Some(EXPLICIT) {
                    Key::default()
                } else {
                    Key::new(signature(tonic, mode.unwrap_or(0)))
                }
            }),
        };
        if key.is_none() {
            rest = words;
        }
        let mut others = Vec::new();
        for word in rest {
            match accidental(word) {
                Some((step, alter)) => {
                    key.get_or_insert_default().changed[step] = Some(alter);
                }
                None => others.push(*word),
            }
        }
        (key, others)
    }
}

/// `exp`: every accidental of the key is written out.
const EXPLICIT: i8 = i8::MAX;

/// The note a word names as a key, in fifths from C, and the mode in the same
/// word.
fn tonic(word: &str) -> Option<(i8, Option<i8>)> {
    let letter = word.chars().next().filter(char::is_ascii_uppercase)?;
    let step = pitch::step(letter)?;
    let mut fifths = [0, 2, 4, -1, 1, 3, 5][step];
    let mut mode = &word[1..];
    if let Some(rest) = mode.strip_prefix(['#', '\u{266f}']) {
        fifths += 7;
        mode = rest;
    } else if let Some(rest) = mode.strip_prefix(['b', '\u{266d}']) {
        fifths -= 7;
        mode = rest;
    }
    if mode.is_empty() {
        return Some((fifths, None));
    }
    mode_of(mode).map(|m| (fifths, Some(m)))
}

fn mode_of(word: &str) -> Option<i8> {
    if word == "m" {
        return Some(3);
    }
    let start = word.get(..3)?.to_ascii_lowercase();
    if start == "exp" {
        return Some(EXPLICIT);
    }
    let whole = word.chars().all(|c| c.is_ascii_alphabetic());
    let found = MODES.iter().find(|(name, _)| whole && *name == start);
    found.map(|(_, less)| *less)
}

fn signature(tonic: i8, less: i8) -> KeySignature {
    KeySignature {
        fifths: (tonic - less).clamp(-7, 7),
        mode: if less == 3 {
            KeyMode::Minor
        } else {
            KeyMode::Major
        },
    }
}

/// `^f`: the step and its accidental.
fn accidental(word: &str) -> Option<(usize, i8)> {
    let letter = word.chars().last()?;
    let alter = match &word[..word.len() - letter.len_utf8()] {
        "^" => 1,
        "^^" => 2,
        "_" => -1,
        "__" => -2,
        "=" => 0,
        _ => return None,
    };
    Some((pitch::step(letter)?, alter))
}

/// The name of a key signature.
pub(crate) fn name(key: KeySignature) -> &'static str {
    let at = usize::try_from(key.fifths.clamp(-7, 7) + 7).unwrap_or(7);
    match key.mode {
        KeyMode::Major => MAJORS[at],
        KeyMode::Minor => MINORS[at],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fifths(text: &str) -> i8 {
        let words: Vec<&str> = text.split_whitespace().collect();
        Key::read(&words).0.expect(text).signature.fifths
    }

    #[test]
    fn keys_have_many_names() {
        for sharps in [
            "G", "Em", "DMix", "ADor", "BPhr", "CLyd", "F#Loc", "A dorian", "E minor", "G major",
        ] {
            assert_eq!(fifths(sharps), 1, "{sharps}");
        }
        for flats in [
            "Eb", "Cm", "BbMix", "F Dor", "GPhr", "Ablyd", "DLoc", "C MIN", "Caeo",
        ] {
            assert_eq!(fifths(flats), -3, "{flats}");
        }
        assert_eq!(fifths("none"), 0);
        assert_eq!(fifths("HP"), 2);
    }

    #[test]
    fn every_key_reads_back() {
        for fifths in -7..=7 {
            for mode in [KeyMode::Major, KeyMode::Minor] {
                let signature = KeySignature { fifths, mode };
                assert_eq!(Key::read(&[name(signature)]).0, Some(Key::new(signature)));
            }
        }
    }

    #[test]
    fn keys_may_have_accidentals_of_their_own() {
        let (key, others) = Key::read(&["D", "Phr", "^f", "clef=bass"]);
        let key = key.unwrap();
        assert_eq!(key.signature.fifths, -2);
        // B and E flat, F sharp.
        assert_eq!(
            [0, 1, 2, 3, 4, 5, 6].map(|s| key.alter(s)),
            [0, 0, -1, 1, 0, 0, -1]
        );
        assert_eq!(others, ["clef=bass"]);
        let (key, _) = Key::read(&["D", "exp", "_b", "_e", "^f"]);
        let key = key.unwrap();
        assert_eq!(
            [0, 1, 2, 3, 4, 5, 6].map(|s| key.alter(s)),
            [0, 0, -1, 1, 0, 0, -1]
        );
    }

    #[test]
    fn a_clef_is_no_key() {
        assert_eq!(Key::read(&["bass"]), (None, vec!["bass"]));
        assert_eq!(Key::read(&["clef=alto", "middle=d"]).0, None);
        assert_eq!(Key::read(&[]).0, None);
        assert_eq!(Key::read(&["Allegro"]).0, None);
    }
}
