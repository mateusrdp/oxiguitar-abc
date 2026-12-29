// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Notes as letters: the pitch of a letter with its octave marks, and the
//! letters of a pitch.

use oxiguitar_model::{KeySignature, Pitch, Spelling};

/// Semitones above C of each step, from C.
pub(crate) const NATURALS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

const LETTERS: [char; 7] = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];

/// The step a letter names, from C, whatever its case.
pub(crate) fn step(letter: char) -> Option<usize> {
    let letter = letter.to_ascii_uppercase();
    LETTERS.iter().position(|l| *l == letter)
}

/// A step in an octave: `C` is middle C, `c` the one above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Letter {
    /// From C.
    pub(crate) step: usize,
    /// 4 for the octave of middle C.
    pub(crate) octave: i32,
}

impl Letter {
    /// The MIDI number of the letter without an accidental.
    pub(crate) fn natural(self) -> i32 {
        NATURALS[self.step] + 12 * (self.octave + 1)
    }

    /// The letter's text, with its octave marks.
    pub(crate) fn text(self) -> String {
        let letter = LETTERS[self.step];
        if self.octave > 4 {
            let marks = usize::try_from(self.octave - 5).unwrap_or(0);
            format!("{}{}", letter.to_ascii_lowercase(), "'".repeat(marks))
        } else {
            let marks = usize::try_from(4 - self.octave).unwrap_or(0);
            format!("{letter}{}", ",".repeat(marks))
        }
    }

    /// The letter and accidental a pitch is written with.
    pub(crate) fn of(pitch: Pitch, spelling: Spelling) -> Letter {
        Letter {
            step: usize::from(spelling.step).min(6),
            octave: spelling.octave(pitch),
        }
    }
}

/// The spelling of `pitch` that isn't chosen for it.
pub(crate) fn automatic(pitch: Pitch, key: KeySignature) -> Spelling {
    Spelling::automatic(pitch, key)
}

/// An accidental's text.
pub(crate) fn accidental(alter: i8) -> &'static str {
    match alter {
        ..=-2 => "__",
        -1 => "_",
        0 => "=",
        1 => "^",
        2.. => "^^",
    }
}

/// The open strings a `%%strtab` directive names, from the lowest: letters
/// (`E,A,DGBe`), or notes with the number of their octave (`E2,A2,D3`). As
/// MIDI numbers of what is written there; `None` for anything else.
pub(crate) fn strings(text: &str) -> Option<Vec<i32>> {
    let text = text.trim();
    if text.contains(|c: char| c.is_ascii_digit()) {
        return text
            .split(',')
            .map(|note| scientific(note.trim()))
            .collect();
    }
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let (alter, letter) = match c {
            '^' => (1, chars.next()?),
            '_' => (-1, chars.next()?),
            c => (0, c),
        };
        let mut octave = if letter.is_ascii_lowercase() { 5 } else { 4 };
        let step = step(letter)?;
        while let Some(mark) = chars.next_if(|c| matches!(c, ',' | '\'')) {
            octave += if mark == ',' { -1 } else { 1 };
        }
        out.push(Letter { step, octave }.natural() + alter);
    }
    (!out.is_empty() && out.len() <= 12).then_some(out)
}

/// "F#3" as a MIDI number.
fn scientific(note: &str) -> Option<i32> {
    let mut chars = note.chars();
    let step = step(chars.next()?)?;
    let rest = chars.as_str();
    let (alter, octave) = match rest.chars().next()? {
        '#' => (1, &rest[1..]),
        'b' => (-1, &rest[1..]),
        _ => (0, rest),
    };
    let octave = octave
        .parse::<i32>()
        .ok()
        .filter(|o| (-1..=9).contains(o))?;
    Some(Letter { step, octave }.natural() + alter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_their_octaves() {
        let text = |midi: u8| {
            let pitch = Pitch(midi);
            Letter::of(pitch, automatic(pitch, KeySignature::default())).text()
        };
        assert_eq!(
            [36, 48, 60, 72, 84].map(text),
            ["C,,", "C,", "C", "c", "c'"]
        );
        // B sharp is written in the octave below where it sounds.
        let sharp = Spelling { step: 6, alter: 1 };
        assert_eq!(Letter::of(Pitch(60), sharp).text(), "B,");
    }

    #[test]
    fn tunings_have_two_ways_to_be_written() {
        let standard = [40, 45, 50, 55, 59, 64];
        assert_eq!(strings("E,,A,,D,G,B,E").as_deref(), Some(&standard[..]));
        assert_eq!(strings("E2,A2,D3,G3,B3,E4").as_deref(), Some(&standard[..]));
        assert_eq!(strings("_E,^F").as_deref(), Some(&[51, 66][..]));
        assert_eq!(strings("Eb2,F#3").as_deref(), Some(&[39, 54][..]));
        assert_eq!(strings("guitar"), None);
        assert_eq!(strings(""), None);
    }
}
