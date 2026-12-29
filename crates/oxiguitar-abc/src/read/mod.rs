// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! A song's lines as a score. This module reads its fields and keeps its
//! voices; `music` reads the lines of notes, `finish` puts the voices
//! together into tracks and bars.
//!
//! Nothing in a song refuses it: ABC is written by hand, and every program
//! that reads it passes over what it doesn't know. So do we, and the log says
//! what was passed over.

mod finish;
mod music;

pub(crate) use finish::lay_on_strings;
pub(crate) use music::grace_unit;

use std::collections::HashMap;

use oxiguitar_model::{
    Beat, Clef, Direction, Dynamic, Hairpin, KeySignature, Marker, Pitch, Ratio, Score, ScoreInfo,
    TimeSignature, Tuplet,
};

use crate::book::{Book, Line, field};
use crate::key::Key;
use crate::length::ratio;
use crate::log::Log;
use crate::lyrics::{self, Syllable};
use crate::{Hidden, Imported, ReadError, marks, pitch, text};

/// The most of anything in a song. A few characters (`Z4000|`) could
/// otherwise ask for any amount of memory.
const MOST_BARS: usize = 5_000;
const MOST_BEATS: usize = 400_000;
const MOST_VOICES: usize = 128;

/// The fields that say something about a song and have no place of their own
/// in a score: they become notes under it, with these words before them.
pub(crate) const LABELS: [(char, &str); 9] = [
    ('A', "Area"),
    ('B', "Book"),
    ('D', "Discography"),
    ('F', "File"),
    ('G', "Group"),
    ('H', "History"),
    ('O', "Origin"),
    ('R', "Rhythm"),
    ('S', "Source"),
];

/// The place of a text in a score's header.
type Place = fn(&mut ScoreInfo) -> &mut String;

/// What a score says of a song and ABC has no field for: written as notes
/// (`N:Artist: ...`), and read back from them.
pub(crate) const NOTES: [(&str, Place); 5] = [
    ("Artist", |i| &mut i.artist),
    ("Album", |i| &mut i.album),
    ("Words", |i| &mut i.words),
    ("Copyright", |i| &mut i.copyright),
    ("Instructions", |i| &mut i.instructions),
];

pub(crate) fn score(book: &Book<'_>, song: usize) -> Result<Imported, ReadError> {
    let Some(lines) = book.songs.get(song) else {
        return Err(ReadError(if book.songs.is_empty() {
            "There is no music in it.".to_owned()
        } else {
            format!("It has no song {}.", song + 1)
        }));
    };
    let mut reader = Reader::new(book.strict);
    for line in &book.header {
        reader.header_line(*line);
    }
    for line in lines {
        reader.line(*line);
    }
    reader.start_music();
    Ok(finish::finish(reader))
}

/// A meter as `M:` says it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Meter {
    /// `None` until the song has said one.
    signature: Option<TimeSignature>,
    /// `M:none`, or no `M:` at all.
    free: bool,
}

/// How far accidentals reach (`%%propagate-accidentals`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Reach {
    Note,
    Octave,
    /// The standard's default: the same note in every octave, until the bar
    /// ends.
    #[default]
    Pitch,
}

/// What a voice's fields say about it, or about what its letters mean.
#[derive(Clone, Debug, Default, PartialEq)]
struct Settings {
    name: String,
    short_name: String,
    /// The clef; `None` until the text names one.
    clef: Option<Clef>,
    /// Only tablature is shown (`clef=tab`).
    only_tablature: bool,
    /// Octaves that the clef's 8 moves the sound by.
    clef_octave: i32,
    /// Semitones the sound is moved by.
    transpose: i32,
    /// Octaves the letters are moved by.
    octave: i32,
    /// Semitones from the letters to the notes on the staff (`middle=`).
    middle: i32,
    /// The open strings from the lowest, as letters mean them.
    strings: Option<Vec<i32>>,
    capo: u8,
    program: Option<u8>,
    percussion: bool,
    volume: Option<u8>,
    pan: Option<u8>,
}

impl Settings {
    /// Semitones from a letter to its sound.
    fn sounds(&self) -> i32 {
        12 * (self.octave + self.clef_octave) + self.transpose
    }

    /// Semitones from a letter to its place on the staff.
    fn written(&self) -> i32 {
        12 * self.octave - self.middle
    }
}

/// A note, a chord, a rest or a placeholder as it is read: its place in the
/// bar and its note values come later, when its neighbours are known.
#[derive(Clone, Debug)]
struct RawBeat {
    beat: Beat,
    /// Without its tuplet.
    length: Ratio,
    tuplet: Option<Tuplet>,
    /// There is a space before it, so no beam comes from the note before.
    apart: bool,
    fermata: bool,
    chord: Option<String>,
    /// The letters of its notes, with their accidentals.
    letters: Vec<Named>,
}

/// A note's letter, with the accidental it sounds with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Named {
    letter: pitch::Letter,
    alter: i8,
}

/// A bar of one voice.
#[derive(Clone, Debug, Default)]
struct RawBar {
    /// The voice, and what `&` lays over it.
    layers: Vec<Vec<RawBeat>>,
    meter: Meter,
    key: KeySignature,
    clef: Option<Clef>,
    repeat_start: bool,
    repeat_end: Option<u8>,
    endings: u16,
    double: bool,
    marker: Option<Marker>,
    directions: Vec<Direction>,
    /// Tempo changes, each before beat `.1` of layer `.0`.
    tempos: Vec<(usize, usize, Tempo)>,
}

/// What `Q:` says.
#[derive(Clone, Debug, Default, PartialEq)]
struct Tempo {
    /// Quarter notes a minute; `None` where there are only words.
    bpm: Option<f64>,
    label: String,
}

/// What a bar line says about the bar after it.
#[derive(Clone, Debug, Default)]
struct Opening {
    /// A repeated part starts, and is played this many times.
    repeat: Option<u8>,
    marker: Option<Marker>,
    tempos: Vec<Tempo>,
}

/// A note with a tie to the next one.
#[derive(Clone, Copy, Debug)]
struct Tied {
    named: Named,
    string: Option<u8>,
}

/// Where notes go that `&` lays over the bars before.
#[derive(Clone, Copy, Debug)]
struct Overlay {
    bar: usize,
    last: usize,
    layer: usize,
}

/// A voice while it is read.
#[derive(Clone, Debug)]
struct Voice {
    id: String,
    settings: Settings,
    /// The sounds of its open strings from the highest, where it names them.
    strings: Vec<Pitch>,
    unit: Ratio,
    meter: Meter,
    key: Key,
    bars: Vec<RawBar>,
    /// The last bar goes on.
    open: bool,
    overlay: Option<Overlay>,
    opening: Opening,
    /// How many times the part since the last `|:` is played, where that
    /// said.
    times: Option<u8>,
    /// The endings the next bars belong to.
    endings: u16,
    /// Accidentals in this bar, by step and by octave (the standard's reach
    /// is every octave: 0).
    accidentals: HashMap<(usize, i32), i8>,
    tied: Vec<Tied>,
    slurs: usize,
    hairpin: Option<Hairpin>,
    dynamic: Dynamic,
    /// The tuplet the next notes belong to, and how many.
    tuplet: Option<(Tuplet, usize)>,
    /// What `>` or `<` makes of the next note's length.
    broken: Option<Ratio>,
    /// The bar of every note lyrics can be on.
    sung: Vec<usize>,
    /// The first note of the last line of music.
    line_start: usize,
    /// The first note that no `w:` line has passed (standard 2.1).
    unsung: usize,
    /// Which verse the next `w:` line is, and the notes it is under.
    verse: usize,
    verses: Vec<Vec<Syllable>>,
}

struct Reader {
    strict: bool,
    log: Log,
    info: ScoreInfo,
    hidden: Hidden,
    /// The song's fields are over: `K:` has been read.
    in_music: bool,
    /// What `L:`, `M:` and `K:` say before any voice does.
    unit: Option<Ratio>,
    meter: Meter,
    key: Key,
    settings: Settings,
    tempo: Option<Tempo>,
    reach: Reach,
    /// `+` marks decorations in this song, as `!` does in others.
    plus_marks: bool,
    symbols: HashMap<char, String>,
    voices: Vec<Voice>,
    current: Option<usize>,
    grouping: Option<String>,
    beats: usize,
    /// The field that `+:` goes on with.
    last_field: Option<(char, String)>,
    /// The last line of music ends with a backslash: the next goes on.
    joined: bool,
    /// The number of the line being read.
    at: usize,
}

impl Reader {
    fn new(strict: bool) -> Reader {
        let letters = marks::LETTERS.iter();
        Reader {
            strict,
            log: Log::default(),
            info: ScoreInfo::default(),
            hidden: Hidden::default(),
            in_music: false,
            unit: None,
            meter: Meter {
                signature: None,
                free: true,
            },
            key: Key::default(),
            settings: Settings::default(),
            tempo: None,
            reach: Reach::default(),
            plus_marks: false,
            symbols: letters.map(|(l, mark)| (*l, (*mark).to_owned())).collect(),
            voices: Vec::new(),
            current: None,
            grouping: None,
            beats: 0,
            last_field: None,
            joined: false,
            at: 0,
        }
    }

    fn here(&self) -> String {
        format!("line {}", self.at)
    }

    fn lost(&mut self, what: impl Into<String>) {
        let here = self.here();
        self.log.lost(what, here);
    }

    /// A line of the file's header.
    fn header_line(&mut self, line: Line<'_>) {
        self.at = line.number;
        if let Some(directive) = line.text.strip_prefix("%%") {
            self.directive(text::uncommented(directive));
        } else if let Some((name, value)) = field(line.text) {
            self.field(name, text::uncommented(value).trim());
        }
    }

    /// A line of the song.
    fn line(&mut self, line: Line<'_>) {
        self.at = line.number;
        let whole = line.text.trim_end();
        if let Some(directive) = whole.strip_prefix("%%") {
            return self.directive(text::uncommented(directive));
        }
        let content = text::uncommented(whole);
        if content.trim().is_empty() {
            return;
        }
        let name = field(content).filter(|(name, _)| !self.in_music || in_music(*name));
        match name {
            Some((name, value)) => self.field(name, value.trim()),
            None if self.in_music => self.music_line(content),
            // Old files go on with their history on lines of their own.
            None => match self.last_field.clone() {
                Some(('H', _)) => self.field('+', content),
                _ if starts_music(content) => {
                    // A few bars without fields, in a note say.
                    self.start_music();
                    self.music_line(content);
                }
                _ => self.lost("lines before the music that are no fields are left out"),
            },
        }
    }

    /// The header is over, or there is none.
    fn start_music(&mut self) {
        if self.in_music {
            return;
        }
        self.in_music = true;
        let unit = self.unit.unwrap_or_else(|| self.usual_unit());
        self.unit = Some(unit);
        for voice in &mut self.voices {
            voice.unit = unit;
            voice.meter = self.meter;
            voice.key = self.key;
            // What the key's field says of the clef holds where the voice's
            // says nothing.
            let own = &mut voice.settings;
            let general = &self.settings;
            if own.clef.is_none() && !own.only_tablature {
                own.clef = general.clef;
                own.only_tablature = general.only_tablature;
                own.clef_octave = general.clef_octave;
            }
            if own.transpose == 0 {
                own.transpose = general.transpose;
            }
            if own.octave == 0 {
                own.octave = general.octave;
            }
            if own.middle == 0 {
                own.middle = general.middle;
            }
            own.program = own.program.or(general.program);
            own.percussion |= general.percussion;
            own.strings = own.strings.take().or_else(|| general.strings.clone());
        }
    }

    /// A sixteenth in short bars, an eighth in all others (standard, 3.1.7).
    fn usual_unit(&self) -> Ratio {
        let length = self.meter.signature.and_then(TimeSignature::bar_length);
        if !self.meter.free && length.is_some_and(|l| l < ratio(3, 4)) {
            ratio(1, 16)
        } else {
            ratio(1, 8)
        }
    }

    fn voice(&mut self) -> &mut Voice {
        let at = match self.current {
            Some(at) => at,
            // Music before any `V:` in it is the first voice's.
            None if !self.voices.is_empty() => 0,
            None => self.add_voice(""),
        };
        self.current = Some(at);
        &mut self.voices[at]
    }

    fn add_voice(&mut self, id: &str) -> usize {
        self.voices.push(Voice {
            id: id.to_owned(),
            settings: if self.in_music {
                self.settings.clone()
            } else {
                Settings::default()
            },
            strings: Vec::new(),
            unit: self.unit.unwrap_or(ratio(1, 8)),
            meter: self.meter,
            key: self.key,
            bars: Vec::new(),
            open: false,
            overlay: None,
            opening: Opening::default(),
            times: None,
            endings: 0,
            accidentals: HashMap::new(),
            tied: Vec::new(),
            slurs: 0,
            hairpin: None,
            dynamic: Dynamic::default(),
            tuplet: None,
            broken: None,
            sung: Vec::new(),
            line_start: 0,
            unsung: 0,
            verse: 0,
            verses: Vec::new(),
        });
        self.voices.len() - 1
    }

    /// A field, on a line of its own or between brackets in the music.
    fn field(&mut self, name: char, value: &str) {
        if name == '+' {
            let Some((name, before)) = self.last_field.take() else {
                return;
            };
            // It goes on with the field before it, which is read again,
            // whole.
            let whole = format!("{before} {}", value.trim());
            self.undo_field(name, &before);
            return self.field(name, &whole);
        }
        self.last_field = Some((name, value.to_owned()));
        let decoded = || text::decoded(value);
        match name {
            'T' if self.in_music => self.section(Marker {
                text: decoded(),
                ..Marker::default()
            }),
            'T' if self.info.title.is_empty() => self.info.title = decoded(),
            'T' => join(&mut self.info.subtitle, &decoded()),
            'C' => join(&mut self.info.music, &decoded()),
            'Z' => join(&mut self.info.transcriber, &decoded()),
            'N' => self.notice(decoded()),
            'W' => self.info.notices.push(decoded()),
            'I' => self.directive(value),
            'K' => self.key_field(value),
            'L' => self.unit_field(value),
            'M' => self.meter_field(value),
            'Q' => self.tempo_field(value),
            'P' => self.part_field(value),
            'V' => self.voice_field(value),
            'U' => self.symbol_field(value),
            'w' => self.words_field(value),
            's' => self.lost("symbol lines (s:) are left out"),
            'm' => self.lost("macros (m:) are left out"),
            // Remarks and numbers say nothing about the music.
            'r' | 'X' => {}
            name => {
                if let Some((_, label)) = LABELS.iter().find(|(l, _)| *l == name)
                    && !value.is_empty()
                {
                    self.info.notices.push(format!("{label}: {}", decoded()));
                }
            }
        }
    }

    /// Takes back a field that another line goes on with, where reading it
    /// again would say it twice.
    fn undo_field(&mut self, name: char, value: &str) {
        let said = text::decoded(value);
        let cut = |text: &mut String| {
            if let Some(before) = text.strip_suffix(&said) {
                *text = before.trim_end_matches("; ").to_owned();
            }
        };
        match name {
            'T' if !self.in_music && self.info.subtitle.is_empty() => cut(&mut self.info.title),
            'T' if !self.in_music => cut(&mut self.info.subtitle),
            'C' => cut(&mut self.info.music),
            'Z' => cut(&mut self.info.transcriber),
            'w' => {
                let verse = self.voice().verse.saturating_sub(1);
                self.voice().verse = verse;
            }
            'N' | 'W' => {
                self.info.notices.pop_if(|n| n.ends_with(&said));
            }
            name if LABELS.iter().any(|(l, _)| *l == name) => {
                self.info.notices.pop_if(|n| n.ends_with(&said));
            }
            _ => {}
        }
    }

    /// `N:`, which also holds what a score has a place for and ABC has not.
    fn notice(&mut self, text: String) {
        for (label, place) in NOTES {
            let value = text.strip_prefix(label).and_then(|t| t.strip_prefix(": "));
            if let Some(value) = value {
                return join(place(&mut self.info), value);
            }
        }
        if !text.is_empty() {
            self.info.notices.push(text);
        }
    }

    /// `L:1/8`.
    fn unit_field(&mut self, value: &str) {
        let unit = fraction(value).filter(|u| *u > Ratio::ZERO && *u <= Ratio::from_integer(4));
        let Some(unit) = unit else {
            return self.lost("a unit length (L:) that is no length is left out");
        };
        if self.in_music {
            self.voice().unit = unit;
        } else {
            self.unit = Some(unit);
        }
    }

    /// `M:6/8`, `M:C|`, `M:none`, `M:(2+3+2)/8`.
    fn meter_field(&mut self, value: &str) {
        let signature = match value {
            "none" | "" => None,
            "C" => Some(TimeSignature::COMMON),
            "C|" => Some(TimeSignature {
                numerator: 2,
                denominator: 2,
            }),
            other => {
                let Some(signature) = signature(other) else {
                    return self.lost("a meter (M:) OxiGuitar doesn't know is left out");
                };
                Some(signature)
            }
        };
        let change = |meter: &mut Meter| {
            meter.free = signature.is_none();
            meter.signature = signature.or(meter.signature);
        };
        if self.in_music {
            change(&mut self.voice().meter);
        } else {
            change(&mut self.meter);
        }
    }

    /// `Q:"Allegro" 1/4=120`, and the older `Q:120` and `Q:C2=60`.
    fn tempo_field(&mut self, value: &str) {
        let mut tempo = Tempo::default();
        let mut rest = String::new();
        for (i, part) in value.split('"').enumerate() {
            if i % 2 == 1 {
                join(&mut tempo.label, &text::decoded(part));
            } else {
                rest.push_str(part);
                rest.push(' ');
            }
        }
        let (beats, number) = match rest.split_once('=') {
            Some((beats, number)) => (beats.trim(), number),
            None => ("", rest.as_str()),
        };
        let number: String = number
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let unit = match self.current {
            Some(at) => self.voices[at].unit,
            None => self.unit.unwrap_or_else(|| self.usual_unit()),
        };
        let beat = match beats.strip_prefix('C') {
            // Lengths of the unit note.
            Some(times) => fraction(times)
                .or(Some(Ratio::ONE))
                .and_then(|t| t.checked_mul(unit)),
            None if beats.is_empty() => Some(unit),
            None => beats
                .split_whitespace()
                .map(fraction)
                .try_fold(Ratio::ZERO, |sum, b| sum.checked_add(b?)),
        };
        tempo.bpm = number
            .parse::<f64>()
            .ok()
            .zip(beat)
            .map(|(n, beat)| n * beat.to_f64() * 4.0)
            .filter(|bpm| (1.0..=2000.0).contains(bpm));
        if tempo.bpm.is_none() && tempo.label.is_empty() {
            return self.lost("a tempo (Q:) that says none is left out");
        }
        if !self.in_music {
            self.tempo = Some(tempo);
            return;
        }
        let voice = self.voice();
        let (bar, layer, beat) = voice.now();
        if bar < voice.bars.len() {
            voice.bars[bar].tempos.push((layer, beat, tempo));
        } else if self.tempo.is_none() && bar == 0 {
            self.tempo = Some(tempo);
        } else {
            self.voice().opening.tempos.push(tempo);
        }
    }

    /// `P:A` names a part. In the header it is the order they are played in.
    fn part_field(&mut self, value: &str) {
        if !self.in_music {
            if !value.is_empty() {
                self.lost("the order of the parts (P:) is left out: they play as written");
            }
            return;
        }
        let name = text::decoded(value);
        let (letter, rest) = match name.split_once(". ") {
            Some((letter, rest)) if is_letter(letter) => (letter, rest),
            _ if is_letter(&name) => (name.as_str(), ""),
            _ => ("", name.as_str()),
        };
        self.section(Marker {
            letter: letter.to_owned(),
            text: rest.to_owned(),
            ..Marker::default()
        });
    }

    fn section(&mut self, marker: Marker) {
        if marker.letter.is_empty() && marker.text.is_empty() {
            return;
        }
        let voice = self.voice();
        let place = if voice.open {
            let bar = voice.bars.len() - 1;
            &mut voice.bars[bar].marker
        } else {
            &mut voice.opening.marker
        };
        match place {
            // "P:A" and "T:Chorus" on two lines are one section.
            Some(there) if there.text.is_empty() => there.text = marker.text,
            Some(there) if there.letter.is_empty() => there.letter = marker.letter,
            Some(_) => self.lost("of several names of a section, the first is kept"),
            None => *place = Some(marker),
        }
    }

    /// `K:Am clef=bass`.
    fn key_field(&mut self, value: &str) {
        let pairs = properties(value);
        let words: Vec<&str> = pairs
            .iter()
            .filter(|(name, _)| name.is_empty())
            .map(|(_, word)| *word)
            .collect();
        let (key, others) = Key::read(&words);
        let mut settings: Vec<(&str, &str)> = others.into_iter().map(|w| ("", w)).collect();
        settings.extend(pairs.iter().filter(|(name, _)| !name.is_empty()));
        // An empty field is the key without accidentals.
        let key = key.or_else(|| value.is_empty().then(Key::default));
        if self.in_music {
            if let Some(key) = key {
                self.voice().key = key;
            }
            for (name, value) in settings {
                self.setting(Target::Current, name, value);
            }
        } else {
            self.key = key.unwrap_or(self.key);
            for (name, value) in settings {
                self.setting(Target::Song, name, value);
            }
            self.start_music();
        }
    }

    /// `V:1 name="Tenor" clef=treble-8`.
    fn voice_field(&mut self, value: &str) {
        let (id, rest) = value.split_once(char::is_whitespace).unwrap_or((value, ""));
        if id == "*" {
            for at in 0..self.voices.len() {
                for (name, value) in properties(rest) {
                    self.setting(Target::Voice(at), name, value);
                }
            }
            return;
        }
        let at = match self.voices.iter().position(|v| v.id == id) {
            Some(at) => at,
            None if self.voices.len() < MOST_VOICES => self.add_voice(id),
            None => return self.lost("voices past the 128th are left out"),
        };
        self.current = Some(at);
        for (name, value) in properties(rest) {
            self.setting(Target::Voice(at), name, value);
        }
    }

    fn settings_of(&mut self, target: Target) -> &mut Settings {
        match target {
            Target::Song => &mut self.settings,
            Target::Voice(at) => &mut self.voices[at].settings,
            Target::Current => &mut self.voice().settings,
        }
    }

    /// One of the words of a `K:` or `V:` field.
    fn setting(&mut self, target: Target, name: &str, value: &str) {
        let number = value.parse::<i32>().ok().filter(|n| n.abs() <= 60);
        let settings = self.settings_of(target);
        match (name, number) {
            ("name" | "nm", _) => settings.name = text::decoded(&value.replace("\\n", " ")),
            ("subname" | "snm" | "sname", _) => {
                settings.short_name = text::decoded(&value.replace("\\n", " "));
            }
            ("transpose" | "t", Some(n)) => settings.transpose = n,
            ("octave", Some(n)) => settings.octave = n.clamp(-4, 4),
            ("capo", Some(n)) => settings.capo = u8::try_from(n).unwrap_or(0),
            ("strings", _) => settings.strings = pitch::strings(value),
            ("middle" | "m", _) => {
                let middle = match settings.clef.unwrap_or(Clef::Treble) {
                    Clef::Alto => 60,
                    Clef::Tenor => 57,
                    Clef::Bass | Clef::Bass8vb => 50,
                    _ => 71,
                };
                let named = pitch::strings(value).filter(|v| v.len() == 1);
                settings.middle = named.map_or(0, |v| v[0] - middle);
            }
            ("clef", _) => {
                if !settings.set_clef(value) {
                    self.lost("clefs OxiGuitar doesn't have are left out");
                }
            }
            ("", _) => {
                // A clef alone; anything else is another program's word.
                settings.set_clef(value);
            }
            _ => {}
        }
    }

    /// `U:T = !trill!`.
    fn symbol_field(&mut self, value: &str) {
        let Some((letter, meaning)) = value.split_once('=') else {
            return;
        };
        let mut letters = letter.trim().chars();
        if let (Some(letter), None) = (letters.next(), letters.next()) {
            self.symbols.insert(letter, meaning.trim().to_owned());
        }
    }

    /// `w:` puts syllables on the notes before it.
    fn words_field(&mut self, value: &str) {
        if !self.in_music {
            return;
        }
        let strict = self.strict;
        let voice = self.voice();
        let from = if strict {
            voice.unsung
        } else {
            voice.line_start
        };
        let (syllables, too_many) = lyrics::on_notes(value, &voice.sung[from..]);
        let verse = voice.verse;
        voice.verse += 1;
        if voice.verses.len() <= verse {
            voice.verses.resize(verse + 1, Vec::new());
        }
        let notes = voice.sung.len();
        let line = &mut voice.verses[verse];
        line.resize(notes, Syllable::default());
        line[from..].clone_from_slice(&syllables);
        if too_many {
            self.lost("syllables that have no note are left out");
        }
    }

    /// A stylesheet directive (`%%`), or an instruction (`I:`).
    fn directive(&mut self, line: &str) {
        let line = line.trim();
        let (name, value) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let value = value.trim();
        match name {
            "MIDI" => self.midi(value),
            "score" | "staves" if !self.in_music => self.grouping = Some(value.to_owned()),
            "score" | "staves" => self.lost("voices that change staves are left where they start"),
            "strtab" => {
                let target = self.target();
                let strings = value.split_whitespace().next().unwrap_or_default();
                let strings = pitch::strings(strings);
                self.settings_of(target).strings = strings;
            }
            "propagate-accidentals" => {
                self.reach = match value.chars().next() {
                    Some('n') => Reach::Note,
                    Some('o') => Reach::Octave,
                    _ => Reach::Pitch,
                };
            }
            "decoration" => self.plus_marks = value.starts_with('+'),
            "linebreak" if value.contains('!') => self.plus_marks = true,
            "printtempo" => self.hidden.tempo = matches!(value, "0" | "false" | "no"),
            "barnumbers" | "measurenb" => self.hidden.bar_numbers = value.starts_with('-'),
            // The rest is about how a page looks, or for another program.
            _ => {}
        }
    }

    /// What a directive is about.
    fn target(&self) -> Target {
        match self.current {
            Some(at) => Target::Voice(at),
            None if self.in_music => Target::Current,
            None => Target::Song,
        }
    }

    /// `%%MIDI program 25`, as abc2midi has it, and the standard's
    /// `%%MIDI voice Tb instrument=59`.
    fn midi(&mut self, value: &str) {
        let words: Vec<&str> = value.split_whitespace().collect();
        let number = |at: usize| words.get(at).and_then(|w| w.parse::<u8>().ok());
        let mut target = self.target();
        match words.first().copied() {
            // The channel before the program says nothing here.
            Some("program") => {
                let program = number(2).or(number(1)).filter(|p| *p < 128);
                if let Some(program) = program {
                    self.settings_of(target).program = Some(program);
                }
            }
            Some("channel") => self.settings_of(target).percussion = number(1) == Some(10),
            Some("control") => match (number(1), number(2).filter(|v| *v < 128)) {
                (Some(7), Some(v)) => self.settings_of(target).volume = Some(v),
                (Some(10), Some(v)) => self.settings_of(target).pan = Some(v),
                _ => {}
            },
            Some("voice") => {
                for word in &words[1..] {
                    if let Some(program) = word.strip_prefix("instrument=") {
                        let program = program.parse::<u8>().ok().and_then(|p| p.checked_sub(1));
                        self.settings_of(target).program = program.filter(|p| *p < 128);
                    } else if !word.contains('=')
                        && let Some(at) = self.voices.iter().position(|v| v.id == *word)
                    {
                        target = Target::Voice(at);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Whose settings change.
#[derive(Clone, Copy, Debug)]
enum Target {
    /// Every voice's that says nothing else.
    Song,
    Voice(usize),
    /// The one being written.
    Current,
}

impl Settings {
    /// Takes a clef's name; false where it is none we know. A clef on another
    /// line than usual is the usual one.
    fn set_clef(&mut self, value: &str) -> bool {
        let (name, octave) = if let Some(name) = value.strip_suffix("-8") {
            (name, -1)
        } else if let Some(name) = value.strip_suffix("+8") {
            (name, 1)
        } else {
            (value, 0)
        };
        let clef = match (name.trim_end_matches(|c: char| c.is_ascii_digit()), octave) {
            ("treble" | "G", -1) => Some(Clef::Treble8vb),
            ("treble" | "G", _) => Some(Clef::Treble),
            ("bass" | "F", -1) => Some(Clef::Bass8vb),
            ("bass" | "F", _) => Some(Clef::Bass),
            ("alto" | "C", _) => Some(Clef::Alto),
            ("tenor", _) => Some(Clef::Tenor),
            ("perc" | "P", _) => Some(Clef::Neutral),
            ("tab", _) => None,
            ("none", _) => Some(Clef::Treble),
            _ => return false,
        };
        self.only_tablature = clef.is_none();
        self.percussion |= clef == Some(Clef::Neutral);
        self.clef = clef;
        self.clef_octave = octave;
        true
    }
}

impl Voice {
    /// The bar, the layer and the beat that come next. The bar may not be
    /// there yet.
    fn now(&self) -> (usize, usize, usize) {
        let (bar, layer) = match self.overlay {
            Some(over) => (over.bar, over.layer),
            None if self.open => (self.bars.len() - 1, 0),
            None => return (self.bars.len(), 0, 0),
        };
        let beats = self.bars.get(bar).and_then(|b| b.layers.get(layer));
        (bar, layer, beats.map_or(0, Vec::len))
    }

    /// The bar a note goes in now, which starts if it has to. What the text has
    /// said since the last bar line is about it.
    fn start_bar(&mut self) -> usize {
        if let Some(over) = self.overlay {
            return over.bar;
        }
        if !self.open {
            let opening = std::mem::take(&mut self.opening);
            if opening.repeat.is_some() {
                self.times = opening.repeat;
            }
            self.bars.push(RawBar {
                layers: vec![Vec::new()],
                repeat_start: opening.repeat.is_some(),
                endings: self.endings,
                marker: opening.marker,
                tempos: opening.tempos.into_iter().map(|t| (0, 0, t)).collect(),
                ..RawBar::default()
            });
            self.open = true;
        }
        let bar = self.bars.len() - 1;
        if self.bars[bar].layers[0].is_empty() {
            self.bars[bar].meter = self.meter;
            self.bars[bar].key = self.key.signature;
            self.bars[bar].clef = self.settings.clef;
        }
        bar
    }
}

/// Whether a line that starts with this letter and a colon is a field once
/// the music has begun: the letters of notes and rests aren't.
fn in_music(name: char) -> bool {
    matches!(name, 'H'..='W' | 'h'..='w' | '+' | 'X')
}

/// Whether a line without a field looks like music: a text's words don't.
fn starts_music(line: &str) -> bool {
    let line = line.trim_start();
    line.contains('|')
        || line.chars().all(|c| {
            c.is_ascii_digit() || c.is_whitespace() || "ABCDEFGabcdefgzx,'/^_=()[]".contains(c)
        })
}

/// "A", "B2", "12": the letter of a rehearsal mark.
fn is_letter(text: &str) -> bool {
    (1..=2).contains(&text.len()) && text.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Adds a text to one that may be there already.
fn join(text: &mut String, more: &str) {
    if more.is_empty() {
        return;
    }
    if !text.is_empty() {
        text.push_str("; ");
    }
    text.push_str(more);
}

/// `3/8`, `2`, `/4`.
fn fraction(text: &str) -> Option<Ratio> {
    let (n, d) = text.trim().split_once('/').unwrap_or((text.trim(), "1"));
    let number = |text: &str, empty: i64| match text.trim() {
        "" => Some(empty),
        digits => digits
            .parse::<i64>()
            .ok()
            .filter(|n| (0..=4096).contains(n)),
    };
    if text.trim().is_empty() {
        return None;
    }
    Ratio::new(number(n, 1)?, number(d, 2)?)
}

/// `7/8`, `2+3/8`, `(2+3+2)/8`.
fn signature(text: &str) -> Option<TimeSignature> {
    let (beats, unit) = text.split_once('/').unwrap_or((text, "4"));
    let beats = beats.replace(['(', ')'], "");
    let mut numerator = 0u8;
    for part in beats.split(['+', ' ']).filter(|p| !p.is_empty()) {
        numerator = numerator.checked_add(part.parse().ok()?)?;
    }
    let denominator: u8 = unit.trim().parse().ok()?;
    let usable =
        (1..=64).contains(&numerator) && denominator.is_power_of_two() && denominator <= 64;
    usable.then_some(TimeSignature {
        numerator,
        denominator,
    })
}

/// The words of a `K:` or `V:` field: `name="Tenor sax"` as a name and its
/// value, any other word with an empty name.
fn properties(text: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let end = rest.find(|c: char| c.is_whitespace() || c == '=');
        // "=c" is an accidental of the key.
        let named = end.filter(|at| *at > 0 && rest[*at..].starts_with('='));
        let (name, value) = match named {
            Some(at) => (&rest[..at], &rest[at + 1..]),
            None => ("", rest),
        };
        let (value, after) = if let Some(quoted) = value.strip_prefix('"') {
            quoted.split_once('"').unwrap_or((quoted, ""))
        } else {
            value.split_once(char::is_whitespace).unwrap_or((value, ""))
        };
        out.push((name, value));
        rest = after.trim_start();
    }
    out
}

/// An empty score, for a song that has fields and no music.
fn empty_score() -> Score {
    Score::new()
}
