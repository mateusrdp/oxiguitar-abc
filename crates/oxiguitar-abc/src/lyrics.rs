// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Lyrics between the two ways of writing them. ABC sings on every note, tied
//! ones too, and has signs for a note without a syllable; OxiGuitar has one
//! text whose syllables go on the beats that are struck, one by one.

use oxiguitar_model::{Beat, BeatKind, LyricLine, Staff, lyrics};

use crate::text;

/// A syllable, or a note without one where the text is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Syllable {
    pub(crate) text: String,
    /// The word goes on.
    pub(crate) hyphen: bool,
}

/// What a `w:` line says, in its order.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Item {
    /// For the next note.
    Syllable(Syllable),
    /// On to the next bar.
    Bar,
}

/// Takes a `w:` line apart.
fn items(line: &str) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    let mut current = String::new();
    // "1. Three blind mice": the number belongs to the first syllable.
    let line = line.trim();
    let mut number = line.starts_with(|c: char| c.is_ascii_digit());
    let mut chars = line.chars();
    let mut close = |current: &mut String, out: &mut Vec<Item>, hyphen: bool| {
        if number && !hyphen && !current.contains(char::is_alphabetic) && !current.is_empty() {
            current.push(' ');
            number = false;
            return false;
        }
        number = false;
        let text = text::decoded(&std::mem::take(current));
        out.push(Item::Syllable(Syllable { text, hyphen }));
        true
    };
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('-') => current.push('\u{2011}'),
                Some(other) => current.extend(['\\', other]),
                None => {}
            },
            '~' => current.push(' '),
            '-' => {
                close(&mut current, &mut out, true);
            }
            c if c.is_whitespace() => {
                if !current.trim().is_empty() {
                    close(&mut current, &mut out, false);
                }
            }
            '_' | '*' | '|' => {
                if !current.is_empty() {
                    close(&mut current, &mut out, false);
                }
                out.push(if c == '|' {
                    Item::Bar
                } else {
                    Item::Syllable(Syllable::default())
                });
            }
            c => current.push(c),
        }
    }
    if !current.trim().is_empty() {
        let text = text::decoded(current.trim_end());
        let hyphen = false;
        out.push(Item::Syllable(Syllable { text, hyphen }));
    }
    out
}

/// The syllables of a `w:` line on the notes it is under: for each note, the
/// bar it is in is in `bars`. Gives as many as there are notes, and whether
/// the line has more.
pub(crate) fn on_notes(line: &str, bars: &[usize]) -> (Vec<Syllable>, bool) {
    let mut out: Vec<Syllable> = Vec::with_capacity(bars.len());
    let mut too_many = false;
    // The bar that a `|` in the text ends.
    let mut bar = bars.first().copied();
    for item in items(line) {
        match item {
            Item::Syllable(syllable) if out.len() < bars.len() => out.push(syllable),
            Item::Syllable(syllable) => too_many |= !syllable.text.is_empty(),
            Item::Bar => {
                let next = bars.iter().find(|b| Some(**b) > bar).copied();
                while bars.get(out.len()).is_some_and(|b| Some(*b) == bar) {
                    out.push(Syllable::default());
                }
                bar = next.or(bar);
            }
        }
    }
    out.resize(bars.len(), Syllable::default());
    (out, too_many)
}

/// Whether ABC sings a syllable on `beat`.
pub(crate) fn sings(beat: &Beat) -> bool {
    beat.grace.is_none() && beat.kind == BeatKind::Notes && !beat.notes.is_empty()
}

/// `syllables`, one for each beat that is struck, as OxiGuitar's text.
pub(crate) fn as_text(syllables: &[Syllable]) -> String {
    let mut out = String::new();
    for syllable in syllables {
        // Signs OxiGuitar has no other way to write.
        let text = syllable.text.trim().replace([' ', '\n', '\r', '\t'], "+");
        out.push_str(
            &text
                .replace('-', "\u{2011}")
                .replace('[', "(")
                .replace(']', ")"),
        );
        // A leading space would be trimmed, so an empty beat is a hyphen.
        let leading = out.trim_matches('-').is_empty();
        out.push(if syllable.hyphen || leading { '-' } else { ' ' });
    }
    let end = out.trim_end_matches(' ').len();
    out.truncate(end);
    if out.trim_matches('-').is_empty() {
        out.clear();
    }
    out
}

/// The syllables of a line of lyrics, each with the bar and the beat of the
/// staff's first voice it is on.
pub(crate) fn places(line: &LyricLine, staff: &Staff) -> Vec<((usize, usize), Syllable)> {
    let syllables = lyrics::syllables(&line.text).into_iter().map(|s| Syllable {
        text: s.text,
        hyphen: s.hyphen,
    });
    let beats = lyrics::sung_beats(staff, line.start_bar);
    beats.into_iter().zip(syllables).collect()
}

/// A syllable as a `w:` line has it, with the sign that ends it.
pub(crate) fn as_abc(syllable: &Syllable) -> String {
    let mut out = String::new();
    for c in text::encoded(&syllable.text).chars() {
        match c {
            '-' | '\u{2011}' => out.push_str("\\-"),
            ' ' => out.push('~'),
            // They are signs here, with no way to be themselves.
            '_' | '*' | '|' => {}
            c => out.push(c),
        }
    }
    if out.is_empty() {
        // A word that goes on past a note without a syllable keeps its
        // hyphen.
        return if syllable.hyphen { "-" } else { "*" }.to_owned();
    }
    out.push(if syllable.hyphen { '-' } else { ' ' });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(line: &str, bars: &[usize]) -> Vec<String> {
        let (syllables, _) = on_notes(line, bars);
        let text = |s: Syllable| s.text + if s.hyphen { "-" } else { "" };
        syllables.into_iter().map(text).collect()
    }

    /// The examples of the standard, 5.1 and 5.3.
    #[test]
    fn syllables_go_on_notes() {
        assert_eq!(on("syll-a-ble", &[0; 3]), ["syll-", "a-", "ble"]);
        assert_eq!(on("syll-a--ble", &[0; 4]), ["syll-", "a-", "-", "ble"]);
        assert_eq!(on("syll-a -ble", &[0; 4]), ["syll-", "a", "-", "ble"]);
        assert_eq!(on("time__", &[0; 3]), ["time", "", ""]);
        assert_eq!(on("of~the~day", &[0; 2]), ["of the day", ""]);
        assert_eq!(
            on("1.~Three blind mice", &[0; 3]),
            ["1. Three", "blind", "mice"]
        );
        assert_eq!(on("2. See how", &[0; 2]), ["2. See", "how"]);
        assert_eq!(
            on(r"da\-da * \'etude", &[0; 3]),
            ["da\u{2011}da", "", "étude"]
        );
    }

    #[test]
    fn a_bar_line_goes_on_to_the_next_bar() {
        let bars = [0, 0, 0, 1, 1, 2];
        assert_eq!(on("a | b c | d", &bars), ["a", "", "", "b", "c", "d"]);
        // With enough syllables it says nothing.
        assert_eq!(on("a b c | d", &bars), ["a", "b", "c", "d", "", ""]);
        assert!(on_notes("a b c", &[0, 0]).1);
        assert!(!on_notes("a b", &[0, 0]).1);
    }

    #[test]
    fn texts_of_both_kinds() {
        let syllable = |text: &str, hyphen| Syllable {
            text: text.to_owned(),
            hyphen,
        };
        let all = [
            Syllable::default(),
            syllable("won", true),
            Syllable::default(),
            syllable("der", false),
            Syllable::default(),
            syllable("got to", false),
            Syllable::default(),
        ];
        assert_eq!(as_text(&all), "-won- der  got+to");
        let read: Vec<_> = lyrics::syllables("-won- der  got+to")
            .iter()
            .map(|s| s.text.clone())
            .collect();
        assert_eq!(read, ["", "won", "", "der", "", "got to"]);
        let abc: String = all.iter().map(as_abc).collect();
        assert_eq!(abc, "*won-*der *got~to *");
        assert_eq!(as_text(&[Syllable::default(), Syllable::default()]), "");
    }
}
