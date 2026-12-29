// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! A score as ABC. What the reader makes of the text is the score again,
//! wherever ABC can hold it, and the text is one to read: a few bars to a
//! line, notes grouped as their beams are, and nothing said that goes without
//! saying.

mod beats;

use oxiguitar_model::{
    Clef, KeyMode, KeySignature, MasterBar, NoteValue, Ratio, Score, ScoreInfo, Staff, Track,
};

use crate::length::ratio;
use crate::log::Log;
use crate::lyrics::{self, Syllable};
use crate::marks::{self, Mark};
use crate::read::{LABELS, NOTES};
use crate::text::{encoded, quoted};
use crate::{CREATOR, Hidden, Written, bars, key, log};

/// Bars to a line.
const LINE: usize = 4;

/// The staff voices of a track that have something in them.
#[derive(Clone, Copy, Debug)]
struct Part<'a> {
    track: &'a Track,
    staff: &'a Staff,
    /// The track's number, from 0, and the staff's in it.
    at: [usize; 2],
    /// The voice of the staff.
    voice: usize,
}

impl Part<'_> {
    /// The clef of a bar. ABC's percussion clef makes a voice a drum's, so
    /// notes can't have it.
    fn clef(&self, bar: usize) -> Clef {
        match self.staff.bars.get(bar).map_or(Clef::Treble, |b| b.clef) {
            Clef::Neutral if !self.track.instrument.percussion => Clef::Treble,
            clef => clef,
        }
    }
}

struct Writer<'a> {
    score: &'a Score,
    log: Log,
    /// The unit length (`L:`).
    unit: Ratio,
    /// The bars a `|:` stands before.
    opens: Vec<bool>,
}

pub(crate) fn text(score: &Score, copied: Option<Hidden>) -> Written {
    let mut writer = Writer {
        score,
        log: Log::default(),
        unit: unit(score),
        opens: opens(score),
    };
    let mut out = String::new();
    writer.header(&mut out, copied);
    writer.music(&mut out);
    writer.name_losses();
    Written {
        text: out,
        losses: writer.log.into_entries(),
    }
}

/// The unit length: the commonest note value from a sixteenth to a quarter,
/// so that most notes are a letter alone.
fn unit(score: &Score) -> Ratio {
    let values = [NoteValue::Eighth, NoteValue::Sixteenth, NoteValue::Quarter];
    let mut counts = [0usize; 3];
    let staves = score.tracks.iter().flat_map(|t| &t.staves);
    let voices = staves.flat_map(|s| &s.bars).flat_map(|b| &b.voices);
    for beat in voices.flat_map(|v| &v.beats).filter(|b| b.grace.is_none()) {
        if let Some(at) = values.iter().position(|v| *v == beat.duration.value) {
            counts[at] += beat.notes.len().min(1);
        }
    }
    // The first of equals: an eighth, where nothing is commoner.
    let most = counts.iter().max().copied().unwrap_or(0);
    let at = counts.iter().position(|c| *c == most).unwrap_or(0);
    values[at].length()
}

impl<'a> Writer<'a> {
    fn header(&mut self, out: &mut String, copied: Option<Hidden>) {
        let mut line = |text: String| {
            out.push_str(text.trim_end());
            out.push('\n');
        };
        let info = &self.score.info;
        // A copy goes into other texts, where the version of a file has no
        // place.
        if copied.is_none() {
            line("%abc-2.1".to_owned());
        }
        line("X:1".to_owned());
        line(format!("T:{}", encoded(&info.title)));
        for (field, value) in [
            ("T", &info.subtitle),
            ("C", &info.music),
            ("Z", &info.transcriber),
        ] {
            if !value.trim().is_empty() {
                line(format!("{field}:{}", encoded(value)));
            }
        }
        for note in notes(info) {
            line(note);
        }
        line(format!("I:abc-creator {CREATOR}"));
        if let Some(hidden) = copied {
            if hidden.tempo {
                line("%%printtempo 0".to_owned());
            }
            if hidden.bar_numbers {
                line("%%barnumbers -1".to_owned());
            }
        }
        let first = self.score.master_bars.first();
        let meter = first.map_or("4/4".to_owned(), meter);
        line(format!("M:{meter}"));
        line(format!("L:{}", self.unit));
        line(format!(
            "Q:{}",
            tempo(&self.score.tempo_label, Some(self.score.initial_tempo))
        ));
        let parts = self.parts();
        if parts.iter().any(|p| p.voice > 0 || p.at[1] > 0) {
            line(format!("%%score{}", grouping(&parts)));
        }
        for (i, part) in parts.iter().enumerate() {
            for text in self.voice(i, part) {
                line(text);
            }
        }
        let key = first.map(|m| m.key_signature).unwrap_or_default();
        line(format!("K:{}", key::name(key)));
    }

    /// The voices of the score: every staff has at least one.
    fn parts(&self) -> Vec<Part<'a>> {
        let mut out = Vec::new();
        for (i, track) in self.score.tracks.iter().enumerate() {
            for (j, staff) in track.staves.iter().enumerate() {
                let voices = staff.bars.iter().flat_map(|b| {
                    let voices = b.voices.iter().enumerate().rev();
                    voices
                        .filter(|(_, v)| !bars::is_silent(v))
                        .map(|(v, _)| v)
                        .take(1)
                });
                for voice in 0..=voices.max().unwrap_or(0) {
                    out.push(Part {
                        track,
                        staff,
                        at: [i, j],
                        voice,
                    });
                }
            }
        }
        out
    }

    /// The `V:` field of voice `at`, and its strings.
    fn voice(&mut self, at: usize, part: &Part<'_>) -> Vec<String> {
        let mut field = format!("V:{}", at + 1);
        let mut add = |name: &str, value: String| field.push_str(&format!(" {name}={value}"));
        if part.voice == 0 && part.at[1] == 0 {
            if !part.track.name.trim().is_empty() {
                add("name", quoted(&part.track.name));
            }
            if !part.track.short_name.trim().is_empty() {
                add("snm", quoted(&part.track.short_name));
            }
        }
        let staff = part.staff;
        let first = part.clef(0);
        add("clef", clef(first).to_owned());
        if staff.transposition != 0 {
            add("transpose", (-i32::from(staff.transposition)).to_string());
        }
        let tablature = has_strings(part);
        if tablature && staff.capo > 0 {
            add("capo", staff.capo.to_string());
        }
        let mut out = vec![field];
        if tablature {
            // In the letters of the voice, lowest first.
            let strings = staff.tuning.iter().rev();
            let letters: String = strings
                .map(|open| {
                    beats::letters(*open, staff.transposition, first, KeySignature::default())
                })
                .collect();
            out.push(format!("%%strtab {letters}"));
        }
        if tablature && !(staff.show_standard && staff.show_tablature) {
            let here = log::place(0, part.at[0]);
            self.log.note("notation and tablature are both shown", here);
        }
        out
    }

    fn music(&mut self, out: &mut String) {
        let parts = self.parts();
        let count = self.score.master_bars.len();
        let mut states: Vec<beats::State> = parts.iter().map(|_| beats::State::default()).collect();
        let words: Vec<Vec<Words>> = parts.iter().map(words).collect();
        let mut from = 0;
        while from < count {
            let to = self.line_end(from);
            for (i, part) in parts.iter().enumerate() {
                if parts.len() > 1 || from == 0 {
                    out.push_str(&format!("V:{}\n", i + 1));
                }
                if from == 0 {
                    for line in sound(part) {
                        out.push_str(&line);
                        out.push('\n');
                    }
                }
                // One voice says what is about all of them.
                if i == 0
                    && let Some(name) = self.section(from)
                {
                    out.push_str(&format!("P:{name}\n"));
                }
                let line = self.line(part, from..to, i == 0, &mut states[i]);
                out.push_str(&line);
                out.push('\n');
                for verse in &words[i] {
                    out.push_str(&verse.line(part, from..to));
                    out.push('\n');
                }
            }
            from = to;
        }
    }

    /// The bar after the last of the line that starts with bar `from`: a
    /// section starts a line.
    fn line_end(&self, from: usize) -> usize {
        let count = self.score.master_bars.len();
        let most = (from + LINE).min(count);
        let mut others = from + 1..most;
        others.find(|b| self.section(*b).is_some()).unwrap_or(most)
    }

    /// The name of the section that starts at bar `bar`, if one does.
    fn section(&self, bar: usize) -> Option<String> {
        let marker = self.score.master_bars.get(bar)?.marker.as_ref()?;
        let (letter, name) = (encoded(&marker.letter), encoded(&marker.text));
        match (letter.is_empty(), name.is_empty()) {
            (true, true) => None,
            (true, false) => Some(name),
            (false, true) => Some(letter),
            (false, false) => Some(format!("{letter}. {name}")),
        }
    }

    /// Bars of one voice, on a line.
    fn line(
        &mut self,
        part: &Part<'_>,
        range: std::ops::Range<usize>,
        leads: bool,
        state: &mut beats::State,
    ) -> String {
        let masters = &self.score.master_bars;
        let mut out = String::new();
        for bar in range.clone() {
            let master = &masters[bar];
            let previous = bar.checked_sub(1).map(|b| &masters[b]);
            if bar == range.start && self.opens[bar] {
                out.push_str("|: ");
            }
            let new_ending = master.alternate_endings != 0
                && previous.is_none_or(|p| {
                    p.alternate_endings != master.alternate_endings || p.repeat_end.is_some()
                });
            if new_ending {
                out.push_str(&format!("[{} ", endings(master.alternate_endings)));
            }
            let changes = self.changes(part, bar, leads);
            out.push_str(&changes);
            out.push_str(&self.bar(part, bar, leads, state));
            let next = masters.get(bar + 1).filter(|_| bar + 1 < range.end);
            let line = self.bar_line(bar, next.is_some());
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&line);
            if next.is_some() {
                out.push(' ');
            }
        }
        out
    }

    /// The line after bar `bar`; with what the next bar starts with, where
    /// that is on the same line.
    fn bar_line(&self, bar: usize, next_here: bool) -> String {
        let master = &self.score.master_bars[bar];
        let next = self.opens.get(bar + 1).copied();
        let opens = next_here && next == Some(true);
        let ended = master.repeat_end.map(|times| {
            // Endings have the number of times in them.
            let times = if master.alternate_endings != 0 {
                2
            } else {
                times
            };
            ":".repeat(usize::from(times.max(2)) - 1)
        });
        match (ended, next) {
            (Some(colons), _) if opens => format!("{colons}|:"),
            (Some(colons), _) => format!("{colons}|"),
            (None, _) if opens => "|:".to_owned(),
            (None, None) => "|]".to_owned(),
            // The repeat sign on the next line is as thick.
            (None, Some(true)) => "|".to_owned(),
            // An ending goes on until such a line.
            (None, _) if master.double_bar || ends_ending(self.score, bar) => "||".to_owned(),
            _ => "|".to_owned(),
        }
    }

    /// The fields between brackets that a bar starts with.
    fn changes(&self, part: &Part<'_>, bar: usize, leads: bool) -> String {
        let masters = &self.score.master_bars;
        let master = &masters[bar];
        let mut out = String::new();
        // As the reader has it before this bar.
        let said = |bar: usize| (meter(&masters[bar]), says_free(self.score, bar));
        let (now, free) = said(bar);
        let before = bar.checked_sub(1).map_or((now.clone(), false), said);
        if free && !before.1 {
            if before.0 != now {
                out.push_str(&format!("[M:{now}]"));
            }
            out.push_str("[M:none]");
        } else if !free && before != (now.clone(), false) {
            out.push_str(&format!("[M:{now}]"));
        }
        if let Some(previous) = bar.checked_sub(1) {
            if masters[previous].key_signature != master.key_signature {
                out.push_str(&format!("[K:{}]", key::name(master.key_signature)));
            }
            let now = part.clef(bar);
            if now != part.clef(previous) {
                out.push_str(&format!("[K:clef={}]", clef(now)));
            }
        }
        if leads {
            let changes = master.tempo_changes.iter();
            for change in changes.filter(|c| c.position == Ratio::ZERO) {
                out.push_str(&format!("[Q:{}]", tempo(&change.label, Some(change.bpm))));
            }
        }
        out
    }

    /// What no voice says and ABC has no word for.
    fn name_losses(&mut self) {
        let song = "the song";
        for (i, master) in self.score.master_bars.iter().enumerate() {
            let here = log::place(i, 0);
            if master.tempo_changes.iter().any(|c| c.linear) {
                self.log
                    .lost("gradual tempo changes become sudden ones", here.clone());
            }
            if master.triplet_feel != oxiguitar_model::TripletFeel::None {
                self.log
                    .lost("swing and triplet feel are left out", here.clone());
            }
            if master.bar_color.is_some() || master.bar_fill.is_some() {
                self.log.lost("colours of bars are left out", here.clone());
            }
            let shown = master.double_bar || master.repeat_end.is_some();
            let next = self.score.master_bars.get(i + 1);
            if ends_ending(self.score, i) && !shown && next.is_some() && !self.opens[i + 1] {
                self.log
                    .note("endings end with a double bar line", here.clone());
            }
            for direction in &master.directions {
                if marks::text(Mark::Direction(*direction)).is_none() {
                    self.log
                        .lost("double segnos and double codas are left out", here.clone());
                }
            }
            if master.free_time && !says_free(self.score, i) && !bars::is_part(self.score, i) {
                self.log.note("free time is written once", here);
            }
        }
        for (i, track) in self.score.tracks.iter().enumerate() {
            let here = format!("track {}", i + 1);
            if track.mix.mute || track.mix.solo {
                self.log
                    .lost("muted and solo tracks are plain ones", here.clone());
            }
            if track
                .chords
                .iter()
                .any(|c| c.frets.iter().any(Option::is_some))
            {
                self.log.lost(
                    "chords keep their names, and lose their diagrams",
                    here.clone(),
                );
            }
            let coloured = track.staves.iter().flat_map(|s| &s.bars);
            if coloured
                .into_iter()
                .any(|b| b.bar_color.is_some() || b.bar_fill.is_some())
            {
                self.log.lost("colours of bars are left out", here);
            }
        }
        if self.score.tracks.is_empty() && !self.score.master_bars.is_empty() {
            self.log.lost("bars without a track are left out", song);
        }
    }
}

/// Whether a part's notes are written with their strings.
fn has_strings(part: &Part<'_>) -> bool {
    !part.staff.tuning.is_empty() && !part.track.instrument.percussion
}

/// Whether a bar has to say that it is in free time: the reader finds the
/// parts of bars by itself.
fn says_free(score: &Score, bar: usize) -> bool {
    score.master_bars[bar].free_time && !bars::is_part(score, bar)
}

/// What the header knows besides the title, as `N:` and the background
/// fields.
fn notes(info: &ScoreInfo) -> Vec<String> {
    let mut out = Vec::new();
    let mut copy = info.clone();
    for (label, place) in NOTES {
        let value = encoded(place(&mut copy));
        if !value.is_empty() {
            out.push(format!("N:{label}: {value}"));
        }
    }
    for notice in &info.notices {
        let labelled = LABELS.iter().find_map(|(field, label)| {
            let value = notice.strip_prefix(label)?.strip_prefix(": ")?;
            Some(format!("{field}:{}", encoded(value)))
        });
        let plain = encoded(notice);
        if let Some(field) = labelled {
            out.push(field);
        } else if !plain.is_empty() {
            out.push(format!("N:{plain}"));
        }
    }
    out
}

fn meter(master: &MasterBar) -> String {
    let time = master.time_signature;
    format!("{}/{}", time.numerator, time.denominator)
}

/// `"Allegro" 1/4=120`.
fn tempo(label: &str, bpm: Option<f64>) -> String {
    let mut out = String::new();
    if !label.trim().is_empty() {
        out = quoted(label);
        out.push(' ');
    }
    if let Some(bpm) = bpm {
        // Three decimals are more than anyone hears.
        let bpm = (bpm.clamp(1.0, 2000.0) * 1000.0).round() / 1000.0;
        out.push_str(&format!("1/4={bpm}"));
    }
    out
}

fn clef(clef: Clef) -> &'static str {
    match clef {
        Clef::Treble => "treble",
        Clef::Treble8vb => "treble-8",
        Clef::Bass => "bass",
        Clef::Bass8vb => "bass-8",
        Clef::Alto => "alto",
        Clef::Tenor => "tenor",
        Clef::Neutral => "perc",
    }
}

/// ` (1 2) {3 4}`: the voices of a staff in round brackets, the staves of a
/// track in braces.
fn grouping(parts: &[Part<'_>]) -> String {
    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        let same = |other: Option<&Part<'_>>, staff: bool| {
            other.is_some_and(|o| {
                if staff {
                    o.at == part.at
                } else {
                    o.at[0] == part.at[0]
                }
            })
        };
        let before = i.checked_sub(1).and_then(|b| parts.get(b));
        let after = parts.get(i + 1);
        let braces = part.track.staves.len() > 1;
        if !same(before, false) && braces {
            out.push_str(" {");
        }
        if !same(before, true) && same(after, true) {
            out.push_str(" (");
        }
        if !out.ends_with(['(', '{']) {
            out.push(' ');
        }
        out.push_str(&(i + 1).to_string());
        if same(before, true) && !same(after, true) {
            out.push(')');
        }
        if !same(after, false) && braces {
            out.push('}');
        }
    }
    out
}

/// What a voice sounds with, as `%%MIDI` directives: they follow the voice's
/// own field in the music, where every program reads them as that voice's.
fn sound(part: &Part<'_>) -> Vec<String> {
    let mut out = Vec::new();
    let instrument = part.track.instrument;
    if instrument.percussion {
        out.push("%%MIDI channel 10".to_owned());
    }
    out.push(format!(
        "%%MIDI program {}",
        instrument.midi_program.min(127)
    ));
    let usual = oxiguitar_model::Mix::default();
    let mix = part.track.mix;
    let value = |v: f32| (v.clamp(0.0, 127.0)).round();
    if mix.volume != usual.volume {
        out.push(format!("%%MIDI control 7 {}", value(mix.volume * 127.0)));
    }
    if mix.pan != usual.pan {
        out.push(format!(
            "%%MIDI control 10 {}",
            value(mix.pan * 63.0 + 64.0)
        ));
    }
    out
}

/// `1,3-4` for a set of endings.
fn endings(set: u16) -> String {
    let mut out = String::new();
    let mut at = 0;
    while at < 16 {
        if set & (1 << at) == 0 {
            at += 1;
            continue;
        }
        let from = at;
        while at < 16 && set & (1 << at) != 0 {
            at += 1;
        }
        if !out.is_empty() {
            out.push(',');
        }
        out.push_str(&(from + 1).to_string());
        match at - from {
            1 => {}
            2 => out.push_str(&format!(",{at}")),
            _ => out.push_str(&format!("-{at}")),
        }
    }
    out
}

/// The bars that repeated parts start at. A part without a sign starts, to
/// OxiGuitar, at the last repeat or the song's start, and to ABC at the last
/// double bar line as well: where there is one in between, the sign is
/// written.
fn opens(score: &Score) -> Vec<bool> {
    let masters = &score.master_bars;
    let mut out: Vec<bool> = masters.iter().map(|m| m.repeat_start).collect();
    let mut start = 0;
    let mut opened = false;
    let mut parted = false;
    for (bar, master) in masters.iter().enumerate() {
        if master.repeat_start {
            (start, opened, parted) = (bar, true, false);
        }
        if master.repeat_end.is_some() {
            out[start] |= parted && !opened;
            let more = masters
                .get(bar + 1)
                .is_some_and(|m| m.alternate_endings != 0);
            if !more {
                (start, opened, parted) = (bar + 1, false, false);
            }
        } else {
            parted |= master.double_bar || ends_ending(score, bar);
        }
    }
    out
}

/// Whether an ending is over with bar `bar`, and nothing on the page says so.
fn ends_ending(score: &Score, bar: usize) -> bool {
    let endings = |bar: usize| {
        score
            .master_bars
            .get(bar)
            .map_or(0, |m| m.alternate_endings)
    };
    endings(bar) != 0 && endings(bar + 1) == 0
}

/// A verse, as the syllables of beats.
struct Words(Vec<((usize, usize), Syllable)>);

/// The verses of a voice.
fn words(part: &Part<'_>) -> Vec<Words> {
    if part.voice > 0 || part.at[1] > 0 {
        return Vec::new();
    }
    let lines = part.track.lyrics.iter();
    let verses = lines.map(|line| lyrics::places(line, part.staff));
    verses.filter(|v| !v.is_empty()).map(Words).collect()
}

impl Words {
    /// The syllables under the notes of some bars. Every line of music has
    /// one of these, even an empty one: by the standard's version 2.1 the
    /// next line's words would otherwise start here.
    fn line(&self, part: &Part<'_>, range: std::ops::Range<usize>) -> String {
        let mut out = String::from("w:");
        for bar in range {
            let voice = part.staff.bars.get(bar).and_then(|b| b.voices.first());
            let beats = voice.map_or(&[][..], |v| &v.beats[..]);
            for (at, _) in beats.iter().enumerate().filter(|(_, b)| lyrics::sings(b)) {
                let found = self.0.binary_search_by_key(&(bar, at), |(place, _)| *place);
                let syllable = found.map(|i| self.0[i].1.clone()).unwrap_or_default();
                out.push_str(&lyrics::as_abc(&syllable));
            }
        }
        let end = out.trim_end_matches([' ', '*']).len();
        out.truncate(end);
        if out == "w:" {
            out.push('*');
        }
        out
    }
}

/// The accidentals of a key, for notes read in it.
fn in_key(signature: KeySignature) -> key::Key {
    key::Key::new(KeySignature {
        fifths: signature.fifths.clamp(-7, 7),
        mode: KeyMode::Major,
    })
}

/// A length of a quarter note, for bars that have none.
fn quarter() -> Ratio {
    ratio(1, 4)
}
