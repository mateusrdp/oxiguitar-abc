// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Lines of music: notes, bar lines and the signs around them (standard 2.1,
//! section 4).

use oxiguitar_model::{
    Accent, Beat, BeatKind, GraceKind, Harmonic, Note, NoteEffects, NotePlace, Pitch, Ratio, Slide,
    Spelling, StrokeDirection, Tuplet,
};

use super::finish::{TRILL, lay_on_strings, open_strings};
use super::{MOST_BARS, MOST_BEATS, Named, Overlay, RawBar, RawBeat, Reach, Reader, Tied, Voice};
use crate::length::ratio;

use crate::marks::{Mark, mark};
use crate::pitch::{self, Letter};
use crate::text;

/// What stands before a note and belongs to it.
#[derive(Debug, Default)]
struct Before {
    chord: Option<String>,
    texts: Vec<String>,
    marks: Vec<Mark>,
    grace: Vec<RawBeat>,
    /// A space, so no beam comes from the note before.
    space: bool,
    /// Round brackets around the note, as texts: a ghost note.
    brackets: [bool; 2],
}

/// The text of a line, and how far it is read.
struct Cursor<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Cursor<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn second(&self) -> Option<char> {
        self.rest().chars().nth(1)
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, wanted: char) -> bool {
        let there = self.peek() == Some(wanted);
        if there {
            self.at += wanted.len_utf8();
        }
        there
    }

    /// The characters `wanted` takes, as far as they go.
    fn take(&mut self, wanted: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let end = rest.find(|c| !wanted(c)).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    /// The text up to `end`, which is passed over; to the line's end where
    /// there is none.
    fn until(&mut self, end: char) -> &'a str {
        let rest = self.rest();
        let (text, _) = rest.split_once(end).unwrap_or((rest, ""));
        self.at += (text.len() + end.len_utf8()).min(rest.len());
        text
    }

    fn number(&mut self) -> Option<i64> {
        let digits = self.take(|c| c.is_ascii_digit());
        digits.parse().ok().filter(|n| *n <= 4096)
    }

    /// The length after a note, as a multiple: `3/2`, `/`, `//`, `2`.
    fn length(&mut self) -> Ratio {
        let mut length = Ratio::from_integer(self.number().unwrap_or(1));
        while self.eat('/') {
            let by = self.number().filter(|n| *n > 0).unwrap_or(2);
            length = length.checked_mul(ratio(1, by)).unwrap_or(length);
        }
        length
    }
}

impl Reader {
    /// A line of music.
    pub(super) fn music_line(&mut self, line: &str) {
        let joined = std::mem::take(&mut self.joined);
        let voice = self.voice();
        if voice.strings.is_empty() {
            // Once: a later clef moves the notes, not the strings.
            voice.strings = open_strings(&voice.settings).unwrap_or_default();
        }
        if std::mem::take(&mut voice.verse) > 0 {
            voice.unsung = voice.sung.len();
        }
        if !joined {
            voice.line_start = voice.sung.len();
        }
        let line = line.trim_end();
        let mut cursor = Cursor { text: line, at: 0 };
        let mut before = Before {
            space: !joined,
            ..Before::default()
        };
        while let Some(c) = cursor.peek() {
            self.sign(c, &mut cursor, &mut before);
            if self.beats > MOST_BEATS {
                return self.lost("the song is too long: the rest is left out");
            }
        }
        self.leave(before);
    }

    /// What nothing came after: it goes on the last note, or nowhere.
    fn leave(&mut self, mut before: Before) {
        self.trail(&mut before);
    }

    /// What stands before a bar line or a line's end is about the notes that
    /// are there already.
    fn trail(&mut self, before: &mut Before) {
        let marks = std::mem::take(&mut before.marks);
        let texts = std::mem::take(&mut before.texts).join(" ");
        self.hairpins(&marks);
        let voice = self.voice();
        if !before.grace.is_empty() {
            let bar = voice.start_bar();
            let (_, layer, _) = voice.now();
            voice.bars[bar].layers[layer].append(&mut before.grace);
        }
        voice.on_last_bar(&marks);
        if let Some(beat) = voice.last_beat().filter(|_| !texts.is_empty()) {
            let there = &mut beat.beat.text;
            if !there.is_empty() {
                there.push(' ');
            }
            there.push_str(&texts);
        }
    }

    fn sign(&mut self, c: char, cursor: &mut Cursor<'_>, before: &mut Before) {
        let second = cursor.second();
        match c {
            ' ' | '\t' => {
                cursor.next();
                before.space = true;
            }
            '|' | ':' => self.bar_line(cursor, before),
            '[' if matches!(second, Some('|' | ']')) => self.bar_line(cursor, before),
            '[' if second.is_some_and(|c| c.is_ascii_digit() || c == '"') => {
                cursor.next();
                self.ending(cursor);
            }
            '[' if second.is_some_and(|c| c.is_ascii_alphabetic())
                && cursor.rest()[2..].starts_with(':') =>
            {
                cursor.next();
                let name = cursor.next().unwrap_or('r');
                cursor.next();
                let value = cursor.until(']');
                self.field(name, value.trim());
            }
            '[' => {
                cursor.next();
                self.chord(cursor, before);
            }
            '"' => {
                cursor.next();
                let said = cursor.until('"');
                self.quoted(said, before);
            }
            '!' => {
                cursor.next();
                self.decoration('!', cursor, before);
            }
            '+' if self.plus_marks || known_between_pluses(cursor.rest()) => {
                cursor.next();
                self.decoration('+', cursor, before);
            }
            '.' => {
                cursor.next();
                // Otherwise it dots a bar line, a slur or a tie.
                if !matches!(second, Some('|' | '(' | ')' | '-')) {
                    before.marks.push(Mark::Staccato);
                }
            }
            '(' if second.is_some_and(|c| c.is_ascii_digit()) => {
                cursor.next();
                self.tuplet(cursor);
            }
            '(' => {
                cursor.next();
                self.voice().slurs += 1;
            }
            ')' => {
                cursor.next();
                self.end_slur();
            }
            '{' => {
                cursor.next();
                let grace = self.grace(cursor.until('}'));
                before.grace.extend(grace);
            }
            '-' => {
                cursor.next();
                self.tie();
            }
            '>' | '<' => self.broken(cursor.take(|other| other == c)),
            '&' => {
                let times = cursor.take(|c| c == '&').len();
                self.overlay(times);
                before.space = true;
            }
            'z' | 'x' => {
                cursor.next();
                let kind = if c == 'z' {
                    BeatKind::Rest
                } else {
                    BeatKind::Empty
                };
                let length = cursor.length();
                self.add(Vec::new(), kind, length, before);
            }
            'Z' | 'X' => {
                cursor.next();
                let bars = cursor.number().unwrap_or(1);
                self.silent_bars(c == 'Z', usize::try_from(bars).unwrap_or(1));
            }
            'y' => {
                cursor.next();
                cursor.length();
                let marks = std::mem::take(&mut before.marks);
                self.hairpins(&marks);
                self.voice().on_last_bar(&marks);
            }
            '^' | '_' | '=' | 'A'..='G' | 'a'..='g' => {
                let string = on_string(&before.marks);
                if let Some(note) = self.note(cursor, string) {
                    let length = cursor.length();
                    self.add(vec![note], BeatKind::Notes, length, before);
                }
            }
            'H'..='W' | 'h'..='w' | '~' => {
                cursor.next();
                self.symbol(c, before);
            }
            // "| 1": the standard has no space there, but many texts do.
            '1'..='9' if !self.voice().open => self.ending(cursor),
            // Signs for how the page looks: a line's end, a beam to read.
            '\\' if cursor.rest().trim_end() == "\\" => {
                cursor.at = cursor.text.len();
                self.joined = true;
            }
            '$' | '`' | '\\' => {
                cursor.next();
            }
            _ => {
                cursor.next();
                self.lost("signs that ABC doesn't have are left out");
            }
        }
    }

    /// A letter that stands for a decoration or a text.
    fn symbol(&mut self, letter: char, before: &mut Before) {
        let Some(meaning) = self.symbols.get(&letter).cloned() else {
            return self.lost("letters that mean nothing in ABC are left out");
        };
        if let Some(name) = meaning.strip_prefix('!') {
            self.named_mark(name.trim_end_matches('!'), before);
        } else if let Some(said) = meaning.strip_prefix('"') {
            self.quoted(said.trim_end_matches('"'), before);
        }
    }

    /// `!trill!`; an exclamation mark alone ends a line in old files.
    fn decoration(&mut self, sign: char, cursor: &mut Cursor<'_>, before: &mut Before) {
        let rest = cursor.rest();
        let end = rest.find(sign).filter(|end| {
            let name = &rest[..*end];
            !name.is_empty() && !name.contains([' ', '|', '[', ']', ':', '"'])
        });
        if let Some(end) = end {
            cursor.at += end + 1;
            self.named_mark(&rest[..end], before);
        }
    }

    fn named_mark(&mut self, name: &str, before: &mut Before) {
        match mark(name) {
            Some(Mark::Nothing) => {}
            Some(mark) => before.marks.push(mark),
            None if matches!(name, "nil" | "none") => {}
            None => self.lost(format!("{} is left out", described(name))),
        }
    }

    /// `"Am7"` is a chord, `"^slowly"` a text.
    fn quoted(&mut self, said: &str, before: &mut Before) {
        let decoded = text::decoded(said);
        match decoded.strip_prefix(['^', '_', '<', '>', '@']) {
            Some("(") => before.brackets[0] = true,
            Some(")") => before.brackets[1] = true,
            Some(words) if decoded.starts_with('@') => {
                // "@10,20 words": where on the page they go.
                let start = words.trim_start_matches(|c: char| {
                    c.is_ascii_digit() || matches!(c, ',' | '-' | '.')
                });
                before.texts.push(start.trim().to_owned());
            }
            Some(words) => before.texts.push(words.trim().to_owned()),
            None if before.chord.is_none() && !decoded.trim().is_empty() => {
                before.chord = Some(decoded.trim().to_owned());
            }
            None if decoded.trim().is_empty() => {}
            None => self.lost("of several chords on a note, the first is kept"),
        }
    }

    /// A bar line, in any of the shapes the standard asks us to take.
    fn bar_line(&mut self, cursor: &mut Cursor<'_>, before: &mut Before) {
        let start = cursor.at;
        loop {
            let ends = cursor.at > start;
            match (cursor.peek(), cursor.second()) {
                (Some('|' | ':'), _) => {}
                (Some('['), Some('|' | ']')) => {}
                (Some(']'), _) if ends => {}
                _ => break,
            }
            cursor.next();
        }
        let line = &cursor.text[start..cursor.at];
        let last = line.trim_matches(':');
        let (closing, opening) = if last.is_empty() {
            // "::" is ":|:".
            (line.len().div_ceil(2), line.len() / 2)
        } else {
            let left = line.len() - line.trim_start_matches(':').len();
            (left, line.len() - line.trim_end_matches(':').len())
        };
        let times = |colons: usize| u8::try_from(colons + 1).unwrap_or(u8::MAX);
        let invisible = line == "[|]" || line == "[]";
        let double = !invisible && last.len() > 1;

        self.trail(before);
        let voice = self.voice();
        voice.end_bar((closing > 0).then(|| times(closing)), double);
        if opening > 0 {
            voice.opening.repeat = Some(times(opening));
            voice.endings = 0;
        }
        if voice.bars.len() > MOST_BARS {
            self.beats = MOST_BEATS + 1;
        }
        before.space = true;
        // "|1" and ":|2" are short for "| [1".
        if cursor.peek().is_some_and(|c| c.is_ascii_digit()) && !line.ends_with(']') {
            self.ending(cursor);
        }
    }

    /// The numbers of an ending: `1`, `1,3`, `1-3`.
    fn ending(&mut self, cursor: &mut Cursor<'_>) {
        if cursor.eat('"') {
            cursor.until('"');
            return self.lost("endings with words for numbers are left out");
        }
        let list = cursor.take(|c| c.is_ascii_digit() || matches!(c, ',' | '-' | '.'));
        let mut endings = 0u16;
        for range in list.split([',', '.']) {
            let (from, to) = range.split_once('-').unwrap_or((range, range));
            if let (Ok(from), Ok(to)) = (from.parse::<u32>(), to.parse::<u32>()) {
                for ending in from.max(1)..=to.min(16) {
                    endings |= 1 << (ending - 1);
                }
            }
        }
        let voice = self.voice();
        voice.endings = endings;
        if voice.open && voice.overlay.is_none() {
            // In the middle of a bar: the rest of it is a bar of its own.
            voice.end_bar(None, false);
        }
    }

    /// `(3`, `(3:2`, `(3:2:4`.
    fn tuplet(&mut self, cursor: &mut Cursor<'_>) {
        let notes = cursor.number().unwrap_or(0);
        let more = |cursor: &mut Cursor<'_>| cursor.eat(':').then(|| cursor.number());
        let time = more(cursor).flatten();
        let count = more(cursor).flatten();
        let meter = self.voice().meter.signature;
        let threes = meter.is_some_and(|m| m.numerator > 3 && m.numerator.is_multiple_of(3));
        let time = time.unwrap_or(match notes {
            2 | 4 | 8 => 3,
            3 | 6 => 2,
            _ if threes => 3,
            _ => 2,
        });
        let (Ok(notes), Ok(in_time_of)) = (u8::try_from(notes), u8::try_from(time)) else {
            return self.lost("tuplets of too many notes are left out");
        };
        if notes == 0 || in_time_of == 0 {
            return self.lost("tuplets of no notes are left out");
        }
        let count = count.and_then(|c| usize::try_from(c).ok());
        let count = count.unwrap_or(usize::from(notes));
        self.voice().tuplet = Some((Tuplet { notes, in_time_of }, count));
    }

    /// `>` dots the note before it and halves the next one; each more adds a
    /// dot.
    fn broken(&mut self, signs: &str) {
        let dots = u32::try_from(signs.len()).unwrap_or(1).min(3);
        let part = ratio(1, 1 << dots);
        let rest = Ratio::from_integer(2)
            .checked_sub(part)
            .unwrap_or(Ratio::ONE);
        let (last, next) = if signs.starts_with('>') {
            (rest, part)
        } else {
            (part, rest)
        };
        let voice = self.voice();
        if let Some(beat) = voice.last_beat() {
            beat.length = beat.length.checked_mul(last).unwrap_or(beat.length);
            voice.broken = Some(next);
        }
    }

    /// `&` goes back to the start of the bar, `&&` of the bar before it: what
    /// follows sounds with what is there.
    fn overlay(&mut self, times: usize) {
        let voice = self.voice();
        let (here, open) = match voice.overlay {
            Some(over) => (over.last, true),
            None if voice.open => (voice.bars.len() - 1, true),
            None => (voice.bars.len(), false),
        };
        let back = if open { times - 1 } else { times };
        let bar = here.saturating_sub(back);
        let last = if open { here } else { here.saturating_sub(1) };
        if bar >= voice.bars.len() {
            return;
        }
        let layers = voice.bars[bar..=last].iter().map(|b| b.layers.len());
        let layer = layers.max().unwrap_or(1);
        voice.overlay = Some(Overlay { bar, last, layer });
        voice.bars[bar].layers.resize_with(layer + 1, Vec::new);
        voice.forget_accidentals();
        voice.tied.clear();
    }

    /// `Z4`: bars without a note.
    pub(super) fn silent_bars(&mut self, seen: bool, bars: usize) {
        let voice = self.voice();
        let length = voice.meter.signature.and_then(|m| m.bar_length());
        let length = length.unwrap_or(Ratio::ONE);
        let unit = voice.unit;
        for i in 0..bars.min(MOST_BARS) {
            let voice = self.voice();
            if i > 0 {
                voice.end_bar(None, false);
            }
            if voice.bars.len() > MOST_BARS {
                self.beats = MOST_BEATS + 1;
                return;
            }
            let kind = if seen {
                BeatKind::Rest
            } else {
                BeatKind::Empty
            };
            let times = length.checked_div(unit).unwrap_or(Ratio::ONE);
            self.add(Vec::new(), kind, times, &mut Before::default());
        }
    }

    /// A note: its accidental, letter and octave marks, without its length.
    /// `string` is the one the text puts it on.
    fn note(&mut self, cursor: &mut Cursor<'_>, string: Option<u8>) -> Option<(Note, Named)> {
        let sign = cursor.take(|c| matches!(c, '^' | '_' | '='));
        let mut alter = match sign {
            "" => None,
            "^" => Some(1),
            "^^" => Some(2),
            "_" => Some(-1),
            "__" => Some(-2),
            _ => Some(0),
        };
        if alter.is_some()
            && cursor
                .peek()
                .is_some_and(|c| c == '/' || c.is_ascii_digit())
        {
            // "^/": a quarter tone.
            cursor.length();
            alter = Some(0);
            self.lost("quarter tones are left out");
        }
        let letter = cursor.peek().filter(|c| matches!(c, 'A'..='G' | 'a'..='g'));
        let Some(letter) = letter else {
            self.lost("accidentals without a note are left out");
            return None;
        };
        cursor.next();
        let mut octave = if letter.is_ascii_lowercase() { 5 } else { 4 };
        for mark in cursor.take(|c| matches!(c, ',' | '\'')).chars() {
            octave += if mark == ',' { -1 } else { 1 };
        }
        let step = pitch::step(letter)?;
        Some(self.pitched(Letter { step, octave }, alter, string))
    }

    /// The note that a letter and an accidental are in the voice being read.
    fn pitched(&mut self, letter: Letter, alter: Option<i8>, string: Option<u8>) -> (Note, Named) {
        let reach = self.reach;
        let voice = self.voice();
        let place = match reach {
            Reach::Note => None,
            Reach::Octave => Some((letter.step, letter.octave)),
            Reach::Pitch => Some((letter.step, 0)),
        };
        let held = place.and_then(|p| voice.accidentals.get(&p).copied());
        // A tie carries its accidental over the bar line.
        let carried = voice.tied.iter().find(|t| t.named.letter == letter);
        let sounding = alter
            .or(held)
            .or(carried.map(|t| t.named.alter))
            .unwrap_or_else(|| voice.key.alter(letter.step));
        let semitone = letter.natural() + i32::from(sounding);
        // The tie ends on the same sound, whatever its letter is now. One note
        // may be tied on two strings.
        let same = |t: &Tied| t.named.letter.natural() + i32::from(t.named.alter) == semitone;
        let on_string = |t: &Tied| same(t) && string.is_some() && t.string == string;
        let ends = voice.tied.iter().position(on_string);
        let ends = ends.or_else(|| voice.tied.iter().position(same));
        let tied = ends.map(|at| voice.tied.remove(at));
        if let (Some(alter), Some(place)) = (alter, place) {
            voice.accidentals.insert(place, alter);
        }
        let mut sounds = semitone + voice.settings.sounds();
        let written = semitone + voice.settings.written();
        let in_range = (0..=127).contains(&sounds);
        while sounds < 0 {
            sounds += 12;
        }
        while sounds > 127 {
            sounds -= 12;
        }
        let at = |midi: i32| Pitch(u8::try_from(midi).unwrap_or(0));
        let spelling = Spelling {
            step: u8::try_from(letter.step).unwrap_or(0),
            alter: sounding,
        };
        let usual = pitch::automatic(at(written.rem_euclid(12) + 60), voice.key.signature);
        // A drum is a key of its kit: its letter is no name for it.
        let chosen = !voice.settings.percussion && spelling != usual;
        let tie = tied.is_some();
        let string = string.or(tied.and_then(|t| t.string));
        let mut note = Note {
            place: NotePlace::Pitched(at(sounds)),
            tie,
            dynamic: voice.dynamic,
            effects: NoteEffects::default(),
            spelling: chosen.then_some(spelling),
            ..Note::fretted(1, 0)
        };
        if let Some(string) = string
            && let Some(fret) = voice.fret(string, sounds)
        {
            note.place = NotePlace::Fretted { string, fret };
        }
        if !in_range {
            self.lost("notes too high or too low to be heard are moved by octaves");
        }
        let named = Named {
            letter,
            alter: sounding,
        };
        (note, named)
    }

    /// The marks that a single note can have.
    fn mark_note(&mut self, note: &mut Note, marks: &[Mark]) {
        let effects = &mut note.effects;
        for mark in marks {
            match *mark {
                Mark::Staccato => effects.staccato = true,
                Mark::Accent(accent) => {
                    if effects.accent != Some(Accent::Heavy) {
                        effects.accent = Some(accent);
                    }
                }
                Mark::Ornament(ornament) => effects.ornament = Some(ornament),
                Mark::Finger(finger) => effects.left_finger = Some(finger),
                Mark::SlideIn => effects.slides.push(Slide::InFromBelow),
                Mark::Muted => effects.dead = true,
                Mark::Trill => effects.trill = Some(TRILL),
                Mark::Tremolo(speed) => effects.tremolo_picking = Some(speed),
                // Over a fretted note the circle can't mean the open string.
                Mark::Open if matches!(note.place, NotePlace::Fretted { fret: 1.., .. }) => {
                    effects.harmonic = Some(Harmonic::Natural);
                }
                _ => {}
            }
        }
    }

    /// `[CEG]2`: its length is its first note's, times the one after it.
    fn chord(&mut self, cursor: &mut Cursor<'_>, before: &mut Before) {
        let mut notes: Vec<(Note, Named)> = Vec::new();
        let mut inside = Before::default();
        let mut length = None;
        let mut tied = Vec::new();
        loop {
            match cursor.peek() {
                None => {
                    self.lost("chords that aren't closed end with their line");
                    break;
                }
                Some(']') => {
                    cursor.next();
                    break;
                }
                Some('^' | '_' | '=' | 'A'..='G' | 'a'..='g') => {
                    let marks = std::mem::take(&mut inside.marks);
                    let mut note = self.note(cursor, on_string(&marks));
                    if let Some((note, _)) = &mut note {
                        self.mark_note(note, &marks);
                    }
                    let own = cursor.length();
                    if length.is_some_and(|l| l != own) {
                        self.lost("a chord is as long as its first note");
                    }
                    length = length.or(Some(own));
                    if let Some(note) = note {
                        tied.push(cursor.eat('-'));
                        notes.push(note);
                    }
                }
                Some('!') => {
                    cursor.next();
                    self.decoration('!', cursor, &mut inside);
                }
                Some('"') => {
                    cursor.next();
                    let said = cursor.until('"');
                    self.quoted(said, before);
                }
                Some('.') => {
                    cursor.next();
                    inside.marks.push(Mark::Staccato);
                }
                Some(c @ ('H'..='W' | 'h'..='w' | '~')) => {
                    cursor.next();
                    self.symbol(c, &mut inside);
                }
                Some('-') => {
                    cursor.next();
                }
                Some('(' | ')' | ' ') => {
                    cursor.next();
                }
                Some(_) => {
                    cursor.next();
                    self.lost("signs that ABC doesn't have are left out");
                }
            }
        }
        let times = cursor.length();
        if notes.is_empty() {
            return;
        }
        let length = length.unwrap_or(Ratio::ONE);
        let length = length.checked_mul(times).unwrap_or(length);
        self.add(notes, BeatKind::Notes, length, before);
        if tied.contains(&true) {
            self.tie_some(&tied);
        }
    }

    /// The notes between braces: `{/gag}`.
    fn grace(&mut self, inside: &str) -> Vec<RawBeat> {
        let (kind, inside) = match inside.strip_prefix('/') {
            Some(rest) => (GraceKind::BeforeBeat, rest),
            None => (GraceKind::OnBeat, inside),
        };
        let mut cursor = Cursor {
            text: inside,
            at: 0,
        };
        // They are read as a chord's notes are, into beats of their own.
        let mut out: Vec<RawBeat> = Vec::new();
        // The notes around them may be tied to each other.
        let tied = std::mem::take(&mut self.voice().tied);
        let mut before = Before::default();
        let mut chord: Option<Vec<(Note, Named)>> = None;
        while let Some(c) = cursor.peek() {
            let mut done = None;
            match c {
                '^' | '_' | '=' | 'A'..='G' | 'a'..='g' => {
                    let marks = std::mem::take(&mut before.marks);
                    if let Some(mut note) = self.note(&mut cursor, on_string(&marks)) {
                        self.mark_note(&mut note.0, &marks);
                        match &mut chord {
                            Some(notes) => {
                                notes.push(note);
                                cursor.length();
                            }
                            None => done = Some(vec![note]),
                        }
                    }
                }
                '[' => {
                    cursor.next();
                    chord = Some(Vec::new());
                }
                ']' => {
                    cursor.next();
                    done = chord.take().filter(|notes| !notes.is_empty());
                }
                '!' => {
                    cursor.next();
                    self.decoration('!', &mut cursor, &mut before);
                }
                _ => {
                    cursor.next();
                }
            }
            if let Some(notes) = done {
                let length = cursor.length();
                let (notes, letters) = notes.into_iter().unzip();
                out.push(RawBeat {
                    beat: Beat {
                        notes,
                        grace: Some(kind),
                        ..Beat::default()
                    },
                    length,
                    tuplet: None,
                    apart: out.is_empty(),
                    fermata: false,
                    chord: None,
                    letters,
                });
            }
        }
        // The standard leaves their unit to the program: an eighth for one,
        // sixteenths for several, as they are usually engraved.
        let unit = grace_unit(out.len());
        for beat in &mut out {
            beat.length = beat.length.checked_mul(unit).unwrap_or(unit);
        }
        self.voice().tied = tied;
        self.beats += out.len();
        out
    }

    /// Puts a note, a chord or a rest into the voice, with all that stood
    /// before it.
    fn add(
        &mut self,
        notes: Vec<(Note, Named)>,
        kind: BeatKind,
        times: Ratio,
        before: &mut Before,
    ) {
        let mut before = std::mem::take(before);
        let (mut notes, letters): (Vec<Note>, Vec<Named>) = notes.into_iter().unzip();
        self.hairpins(&before.marks);
        let dynamic = before.marks.iter().rev().find_map(|m| match m {
            Mark::Dynamic(d) => Some(*d),
            _ => None,
        });
        if times <= Ratio::ZERO {
            return self.lost("notes of no length are left out");
        }
        for note in &mut notes {
            self.mark_note(note, &before.marks);
            if let Some(dynamic) = dynamic {
                note.dynamic = dynamic;
            }
            if before.brackets == [true; 2] {
                note.effects.ghost = true;
            }
        }
        let voice = self.voice();
        if let Some(dynamic) = dynamic {
            voice.dynamic = dynamic;
        }
        // Grace notes stand before the marks of their note, and are as loud.
        for grace in &mut before.grace {
            for note in &mut grace.beat.notes {
                note.dynamic = voice.dynamic;
            }
            voice.lay(&mut grace.beat.notes);
        }
        voice.lay(&mut notes);
        let bar = voice.start_bar();
        let (_, layer, _) = voice.now();
        let mut length = times.checked_mul(voice.unit).unwrap_or(voice.unit);
        if let Some(part) = voice.broken.take() {
            length = length.checked_mul(part).unwrap_or(length);
        }
        let tuplet = voice.tuplet.take().map(|(tuplet, left)| {
            if left > 1 {
                voice.tuplet = Some((tuplet, left - 1));
            }
            tuplet
        });
        let mut beat = Beat {
            kind,
            notes,
            text: before.texts.join(" "),
            slur: voice.slurs > 0,
            hairpin: voice.hairpin,
            ..Beat::default()
        };
        if kind == BeatKind::Notes {
            // They are sounding now, and a tie to anything else is lost.
            voice.tied.clear();
            if voice.overlay.is_none() {
                voice.sung.push(bar);
            }
        }
        for mark in &before.marks {
            let effects = &mut beat.effects;
            match *mark {
                Mark::Pick(direction) => effects.pick_stroke = Some(direction),
                Mark::Arpeggio => effects.arpeggio = Some(StrokeDirection::Up),
                Mark::Pedal(pedal) => effects.pedal = Some(pedal),
                Mark::Dynamic(dynamic) => effects.dynamic = Some(dynamic),
                Mark::Direction(direction) => {
                    let there = &mut voice.bars[bar].directions;
                    if !there.contains(&direction) {
                        there.push(direction);
                    }
                }
                _ => {}
            }
        }
        let layer = &mut voice.bars[bar].layers[layer];
        layer.extend(before.grace);
        layer.push(RawBeat {
            beat,
            length,
            tuplet,
            apart: before.space,
            fermata: before.marks.contains(&Mark::Fermata),
            chord: before.chord,
            letters,
        });
        self.beats += 1;
    }

    /// Hairpins start and end before the note after them.
    fn hairpins(&mut self, marks: &[Mark]) {
        for mark in marks {
            match mark {
                Mark::HairpinStart(hairpin) => self.voice().hairpin = Some(*hairpin),
                Mark::HairpinEnd => self.voice().hairpin = None,
                _ => {}
            }
        }
    }

    fn end_slur(&mut self) {
        let voice = self.voice();
        voice.slurs = voice.slurs.saturating_sub(1);
        if voice.slurs == 0
            && let Some(beat) = voice.last_beat()
        {
            // A slur is on every note but its last.
            beat.beat.slur = false;
        }
    }

    /// A tie from every note of the last beat.
    fn tie(&mut self) {
        let notes = self.voice().last_beat().map_or(0, |b| b.beat.notes.len());
        self.tie_some(&vec![true; notes]);
    }

    fn tie_some(&mut self, tied: &[bool]) {
        let voice = self.voice();
        let Some(beat) = voice.last_beat() else {
            return;
        };
        let named = beat.letters.iter().zip(&beat.beat.notes).zip(tied);
        voice.tied = named
            .filter(|(_, tied)| **tied)
            .map(|((named, note), _)| Tied {
                named: *named,
                string: note.string(),
            })
            .collect();
    }
}

impl Voice {
    /// The last note, chord or rest where notes go now.
    fn last_beat(&mut self) -> Option<&mut RawBeat> {
        let layer = self.overlay.map_or(0, |over| over.layer);
        let last = match self.overlay {
            Some(over) => over.bar,
            None => self.bars.len().checked_sub(1)?,
        };
        let bars = self.bars[..=last].iter_mut().rev().take(2);
        bars.filter_map(|b| b.layers.get_mut(layer)?.last_mut())
            .find(|b| b.beat.grace.is_none())
    }

    fn forget_accidentals(&mut self) {
        self.accidentals.clear();
    }

    /// Puts notes on strings, where the voice has any.
    fn lay(&self, notes: &mut [Note]) {
        if !self.strings.is_empty() {
            lay_on_strings(notes, &self.strings, i32::from(self.settings.capo));
        }
    }

    /// The fret a sound is at on a string, 1 for the highest.
    fn fret(&self, string: u8, sounds: i32) -> Option<u8> {
        let open = self.strings.get(usize::from(string).checked_sub(1)?)?;
        let fret = sounds - i32::from(open.0) - i32::from(self.settings.capo);
        u8::try_from(fret).ok().filter(|f| *f <= 36)
    }

    /// The bar is over, and with it what a bar line ends.
    fn end_bar(&mut self, repeat: Option<u8>, double: bool) {
        self.forget_accidentals();
        if let Some(over) = &mut self.overlay {
            if over.bar < over.last {
                over.bar += 1;
                let (bar, layer) = (over.bar, over.layer);
                self.bars[bar].layers.resize_with(layer + 1, Vec::new);
                return;
            }
            self.overlay = None;
        }
        // Two bar lines with nothing between them are one: no bar is open,
        // and what the second says is about the bar before both.
        self.open = false;
        let part_ends = repeat.is_some() || double;
        if let Some(bar) = self.bars.last_mut() {
            bar.double |= double;
            if let Some(times) = repeat {
                // "|::" says how often, too.
                let times = times.max(self.times.take().unwrap_or(2));
                bar.repeat_end = bar.repeat_end.max(Some(times));
            }
        }
        if part_ends {
            self.endings = 0;
        }
    }

    /// Marks with no note after them are about the bar before them.
    fn on_last_bar(&mut self, marks: &[Mark]) {
        let Some(RawBar {
            layers, directions, ..
        }) = self.bars.last_mut()
        else {
            return;
        };
        for mark in marks {
            match *mark {
                Mark::Direction(direction) if !directions.contains(&direction) => {
                    directions.push(direction);
                }
                Mark::Fermata => {
                    if let Some(beat) = layers[0].last_mut() {
                        beat.fermata = true;
                    }
                }
                _ => {}
            }
        }
    }
}

/// The string that marks put a note on.
fn on_string(marks: &[Mark]) -> Option<u8> {
    marks.iter().find_map(|m| match m {
        Mark::OnString(n) => Some(*n),
        _ => None,
    })
}

/// Whether a text starts with a decoration in the older way: `+trill+`.
fn known_between_pluses(text: &str) -> bool {
    let name = text[1..].split_once('+').map(|(name, _)| name);
    name.is_some_and(|n| mark(n).is_some())
}

/// The unit of so many grace notes in a row.
pub(crate) fn grace_unit(notes: usize) -> Ratio {
    if notes > 1 { ratio(1, 16) } else { ratio(1, 8) }
}

/// A decoration we leave out, by the name musicians have for it.
fn described(name: &str) -> String {
    let known = match name {
        "roll" => "the Irish roll",
        "tenuto" => "the tenuto line",
        "breath" | "shortphrase" | "mediumphrase" | "longphrase" => "the breath mark",
        "plus" | "+" => "the left-hand pizzicato",
        "snap" => "the snap pizzicato",
        "wedge" => "the wedge",
        "sfz" => "sforzando",
        "5" => "the fifth finger",
        other => return format!("the decoration !{other}!"),
    };
    known.to_owned()
}
