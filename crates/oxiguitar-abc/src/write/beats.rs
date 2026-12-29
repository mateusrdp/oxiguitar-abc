// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The beats of a bar as ABC: letters, lengths and the signs before them.

use std::collections::HashMap;

use oxiguitar_model::{
    Accent, Beaming, Beat, BeatEffects, BeatKind, Clef, Dynamic, Fermata, FermataKind, GraceKind,
    Hairpin, Harmonic, KeySignature, Note, NotePlace, NoteValue, Pitch, Ratio, Slide, Spelling,
    StrokeDirection, Tuplet,
};

use super::{Part, Writer, has_strings, in_key, quarter, tempo};
use crate::length::multiple;
use crate::log::place;
use crate::marks::{self, Mark};
use crate::pitch::{self, Letter};
use crate::read::{grace_unit, lay_on_strings};
use crate::text::quoted;
use crate::{bars, key};

/// What a voice has said so far that holds for its next notes.
#[derive(Debug, Default)]
pub(super) struct State {
    dynamic: Dynamic,
    /// The last dynamic marking shown.
    marked: Option<Dynamic>,
    hairpin: Option<Hairpin>,
    slur: bool,
    /// The notes tied to the next ones, each with its string.
    tied: Vec<(Pitch, Option<u8>)>,
    /// Of the bar being written.
    accidentals: Accidentals,
}

/// The bar being written.
#[derive(Clone, Copy, Debug)]
struct At<'a> {
    part: &'a Part<'a>,
    bar: usize,
    /// Its name in the log.
    here: &'a str,
}

/// The accidentals in a bar so far, as both ways of reading them have it: a
/// sign reaches its octave, or all of them. A note where they disagree has a
/// sign of its own.
#[derive(Debug, Default)]
struct Accidentals {
    key: key::Key,
    octave: HashMap<Letter, i8>,
    everywhere: HashMap<usize, i8>,
}

impl Accidentals {
    fn new(signature: KeySignature) -> Accidentals {
        Accidentals {
            key: in_key(signature),
            octave: HashMap::new(),
            everywhere: HashMap::new(),
        }
    }

    /// The sign a letter needs to sound with `alter`.
    fn sign(&mut self, letter: Letter, alter: i8) -> &'static str {
        let usual = self.key.alter(letter.step);
        let near = self.octave.get(&letter).copied().unwrap_or(usual);
        let any = self.everywhere.get(&letter.step).copied().unwrap_or(usual);
        if near == alter && any == alter {
            return "";
        }
        self.octave.insert(letter, alter);
        self.everywhere.insert(letter.step, alter);
        pitch::accidental(alter)
    }
}

/// The pitch a sound is written as, in the letters of a voice.
fn written(sound: Pitch, transposition: i8, clef: Clef) -> Option<Pitch> {
    let octave = if matches!(clef, Clef::Treble8vb | Clef::Bass8vb) {
        12
    } else {
        0
    };
    let pitch = i32::from(sound.0) + i32::from(transposition) + octave;
    u8::try_from(pitch).ok().filter(|p| *p < 128).map(Pitch)
}

/// The letter of a sound with its accidental, whatever stands around it.
pub(super) fn letters(sound: Pitch, transposition: i8, clef: Clef, key: KeySignature) -> String {
    let pitch = written(sound, transposition, clef).unwrap_or(sound);
    let spelling = pitch::automatic(pitch, key);
    let sign = if spelling.alter == 0 {
        ""
    } else {
        pitch::accidental(spelling.alter)
    };
    format!("{sign}{}", Letter::of(pitch, spelling).text())
}

/// A tuplet over some beats, from the first of them.
#[derive(Clone, Copy, Debug)]
struct Group {
    tuplet: Tuplet,
    beats: usize,
}

impl Writer<'_> {
    /// Bar `bar` of a voice, without its lines.
    pub(super) fn bar(
        &mut self,
        part: &Part<'_>,
        bar: usize,
        leads: bool,
        state: &mut State,
    ) -> String {
        let master = &self.score.master_bars[bar];
        let here = place(bar, part.at[0]);
        let staff_bar = part.staff.bars.get(bar);
        if staff_bar.is_some_and(|b| b.simile.is_some()) {
            self.log.note("repeat signs of bars are written out", &here);
        }
        let voice = staff_bar.and_then(|b| b.voices.get(part.voice));
        let beats = voice.map_or(&[][..], |v| &v.beats[..]);
        if beats.iter().all(|b| b.kind == BeatKind::Empty) {
            return self.nothing(bar, beats, leads);
        }
        let starts = onsets(beats);
        let groups = self.groups(beats, &here);
        state.accidentals = Accidentals::new(master.key_signature);
        let at = At {
            part,
            bar,
            here: &here,
        };
        let mut out = String::new();
        let mut grace: Vec<usize> = Vec::new();
        let mut directions = if leads {
            master.directions.clone()
        } else {
            Vec::new()
        };
        let last = beats.iter().rposition(|b| b.grace.is_none());
        let mut previous: Option<usize> = None;
        for (i, beat) in beats.iter().enumerate() {
            if beat.grace.is_some() {
                grace.push(i);
                continue;
            }
            if let Some(before) = previous
                && !joined(master.time_signature, beats, &starts, before, i)
            {
                out.push(' ');
            }
            if leads {
                for change in &master.tempo_changes {
                    if change.position > Ratio::ZERO && starts[i] == change.position {
                        out.push_str(&format!("[Q:{}]", tempo(&change.label, Some(change.bpm))));
                    }
                }
            }
            if let Some(group) = groups[i] {
                out.push_str(&tuplet(group, master.time_signature.numerator));
            }
            let graces: Vec<&Beat> = grace.drain(..).map(|g| &beats[g]).collect();
            out.push_str(&self.graces(at, &graces, state));
            let next = next_beat(part, bar, i);
            // Signs open a bar, jumps end it.
            let mut marks: Vec<Mark> = Vec::new();
            directions.retain(|d| {
                let now = d.is_sign() || Some(i) == last;
                if now {
                    marks.push(Mark::Direction(*d));
                }
                !now
            });
            let held = |f: &Fermata| f.position == starts[i];
            if let Some(fermata) = master.fermatas.iter().find(|f| held(f)) {
                marks.push(Mark::Fermata);
                if fermata.kind != FermataKind::Medium {
                    self.log
                        .note("short and long fermatas become plain ones", &here);
                }
            }
            out.push_str(&self.beat(at, beat, next, marks, state));
            previous = Some(i);
        }
        if !grace.is_empty() {
            let graces: Vec<&Beat> = grace.iter().map(|g| &beats[*g]).collect();
            out.push(' ');
            out.push_str(&self.graces(at, &graces, state));
        }
        out
    }

    /// A bar with nothing in it, as long as it lasts.
    fn nothing(&self, bar: usize, beats: &[Beat], leads: bool) -> String {
        let master = &self.score.master_bars[bar];
        let own = beats.iter().filter_map(|b| b.duration.length());
        let own = own.fold(Ratio::ZERO, |a, b| a.checked_add(b).unwrap_or(a));
        let full = master.expected_length().unwrap_or(Ratio::ONE);
        // Where the music makes the bar short, the silence is as short.
        let length = if !master.free_time && !bars::is_part(self.score, bar) {
            full
        } else {
            let there = bars::length(self.score, bar);
            [there, own]
                .into_iter()
                .find(|l| *l > Ratio::ZERO)
                .unwrap_or_else(quarter)
        };
        let mut out = String::new();
        if leads {
            for direction in &master.directions {
                out.push_str(&marks::text(Mark::Direction(*direction)).unwrap_or_default());
            }
        }
        out.push('x');
        out.push_str(&multiple(length, self.unit));
        out
    }

    /// Where tuplets start in a bar, and over how many beats: a triplet is
    /// three eighths, or a quarter and an eighth, or whatever fills it.
    fn groups(&mut self, beats: &[Beat], here: &str) -> Vec<Option<Group>> {
        let mut out = vec![None; beats.len()];
        let mut open: Option<(usize, Tuplet, usize, Ratio)> = None;
        for (i, beat) in beats.iter().enumerate() {
            if beat.grace.is_some() {
                continue;
            }
            let tuplet = self.tuplet(&beat.duration.tuplets, here);
            if let Some((start, now, count, _)) = open
                && Some(now) != tuplet
            {
                out[start] = Some(Group {
                    tuplet: now,
                    beats: count,
                });
                open = None;
            }
            let Some(tuplet) = tuplet else {
                continue;
            };
            let written = beat.duration.dotted_length();
            let (start, _, count, length) = open.unwrap_or((i, tuplet, 0, Ratio::ZERO));
            let length = length.checked_add(written).unwrap_or(length);
            let count = count + 1;
            // It is full when its notes make as many of one note value.
            let each = length.checked_div(Ratio::from_integer(i64::from(tuplet.notes)));
            let full = each.is_some_and(|e| {
                let plain = e.numer() == 1 && e.denom().count_ones() == 1;
                plain && count > 1
            });
            if full {
                out[start] = Some(Group {
                    tuplet,
                    beats: count,
                });
                open = None;
            } else {
                open = Some((start, tuplet, count, length));
            }
        }
        if let Some((start, tuplet, count, _)) = open {
            out[start] = Some(Group {
                tuplet,
                beats: count,
            });
        }
        out
    }

    /// The beat's tuplet: ABC has one, so nested ones become one of the same
    /// length.
    fn tuplet(&mut self, tuplets: &[Tuplet], here: &str) -> Option<Tuplet> {
        let first = *tuplets.first()?;
        if tuplets.len() == 1 {
            return Some(first);
        }
        let factor = tuplets
            .iter()
            .try_fold(Ratio::ONE, |all, t| all.checked_mul(t.factor()?));
        let joined = factor.and_then(|f| {
            Some(Tuplet {
                notes: u8::try_from(f.denom()).ok()?,
                in_time_of: u8::try_from(f.numer()).ok()?,
            })
        });
        self.log
            .note("tuplets inside tuplets become one of the same length", here);
        joined.or(Some(first)).filter(|t| t.notes != t.in_time_of)
    }

    /// Grace notes, between their braces.
    fn graces(&mut self, at: At<'_>, beats: &[&Beat], state: &mut State) -> String {
        let here = at.here;
        // They come between notes that are tied.
        let tied = std::mem::take(&mut state.tied);
        let mut out = String::new();
        let mut from = 0;
        while from < beats.len() {
            // Those before the beat have a stroke, those on it none.
            let kind = beats[from].grace;
            let same = beats[from..].iter().take_while(|b| b.grace == kind).count();
            let group = &beats[from..from + same];
            out.push('{');
            if kind == Some(GraceKind::BeforeBeat) {
                out.push('/');
            }
            for beat in group {
                let notes = self.notes(at, beat, None, state);
                out.push_str(&notes);
                let length = beat.duration.dotted_length();
                out.push_str(&multiple(length, grace_unit(same)));
                self.effects(&beat.effects, here);
            }
            out.push('}');
            from += same;
        }
        state.tied = tied;
        out
    }

    /// A beat with everything that belongs to it, in the standard's order:
    /// chord, texts, decorations, notes, length, tie.
    fn beat(
        &mut self,
        at: At<'_>,
        beat: &Beat,
        next: Option<&Beat>,
        mut marks: Vec<Mark>,
        state: &mut State,
    ) -> String {
        let At { part, here, .. } = at;
        let mut out = String::new();
        let chord = beat.chord.and_then(|c| part.track.chords.get(c));
        if let Some(chord) = chord.filter(|c| !c.name.trim().is_empty()) {
            // These would make it a text.
            let name = chord
                .name
                .trim()
                .trim_start_matches(['^', '_', '<', '>', '@']);
            out.push_str(&quoted(name));
        }
        if !beat.text.trim().is_empty() {
            out.push_str(&format!("\"^{}", &quoted(&beat.text)[1..]));
        }
        let ghosts = beat.notes.iter().filter(|n| n.effects.ghost).count();
        if ghosts > 0 && ghosts == beat.notes.len() {
            // The standard's own example of notes in brackets.
            out.push_str("\"<(\"\">)\"");
        } else if ghosts > 0 {
            self.log
                .lost("ghost notes inside chords are plain ones", here);
        }
        if state.hairpin != beat.hairpin {
            if state.hairpin.is_some() {
                out.push_str(match state.hairpin {
                    Some(Hairpin::Crescendo) => "!<)!",
                    _ => "!>)!",
                });
            }
            if let Some(hairpin) = beat.hairpin {
                marks.insert(0, Mark::HairpinStart(hairpin));
            }
            state.hairpin = beat.hairpin;
        }
        self.dynamics(beat, state, &mut marks, here);
        self.beat_marks(beat, &mut marks, here);
        for mark in marks {
            out.push_str(&marks::text(mark).unwrap_or_default());
        }
        let legato = beat.notes.iter().any(|n| n.effects.hammer_pull);
        if legato {
            self.log
                .note("hammer-ons and pull-offs are written as slurs", here);
        }
        let slurred = (beat.slur || legato) && next.is_some();
        if slurred && !state.slur {
            out.push('(');
        }
        let length = multiple(beat.duration.dotted_length(), self.unit);
        match beat.kind {
            BeatKind::Notes if !beat.notes.is_empty() => {
                let notes = self.notes(at, beat, next, state);
                let (notes, tie) = match notes.strip_suffix('-') {
                    Some(notes) => (notes, "-"),
                    None => (&notes[..], ""),
                };
                out.push_str(&format!("{notes}{length}{tie}"));
            }
            BeatKind::Empty => out.push_str(&format!("x{length}")),
            _ => out.push_str(&format!("z{length}")),
        }
        if beat.kind != BeatKind::Notes {
            state.tied.clear();
        }
        if state.slur && !slurred {
            out.push(')');
        }
        state.slur = slurred;
        if next.is_none() && state.hairpin.take().is_some() {
            // A spacer takes the end of what goes on to the last note.
            out.push_str(" !<)!y");
        }
        self.effects(&beat.effects, here);
        self.beat_losses(beat, here);
        out
    }

    /// The notes of a beat, a chord in its brackets. A hyphen at the end ties
    /// all of them to the next beat.
    fn notes(&mut self, at: At<'_>, beat: &Beat, next: Option<&Beat>, state: &mut State) -> String {
        let At { part, bar, here } = at;
        let key = self.score.master_bars[bar].key_signature;
        let clef = part.staff.bars.get(bar).map_or(Clef::Treble, |b| b.clef);
        let sound = |note: &Note| match note.place {
            NotePlace::Pitched(pitch) => Some(pitch),
            NotePlace::Fretted { string, fret } => part.staff.pitch_of(string, fret),
        };
        // Each note with its sound, from the lowest.
        let mut notes: Vec<(Pitch, &Note)> = Vec::with_capacity(beat.notes.len());
        for note in &beat.notes {
            match sound(note) {
                Some(pitch) => notes.push((pitch, note)),
                None => self
                    .log
                    .lost("notes on strings the track doesn't have are left out", here),
            }
        }
        notes.sort_by_key(|(pitch, note)| (*pitch, note.string()));
        if notes.is_empty() {
            return "z".to_owned();
        }
        let strings = self.strings(part, &notes, &state.tied);
        let next = next.map_or(&[][..], |b| &b.notes[..]);
        let goes_on: Vec<bool> = notes
            .iter()
            .map(|(pitch, note)| {
                // Of one note on two strings, the one on the same string.
                let twice = |string| {
                    let mut others = notes.iter().filter(|(p, _)| p == pitch);
                    others.any(|(_, n)| n.string() == string)
                };
                next.iter().any(|n| {
                    let same = n.string() == note.string() || !twice(n.string());
                    n.tie && same && sound(n) == Some(*pitch)
                })
            })
            .collect();
        state.tied = notes
            .iter()
            .zip(&goes_on)
            .filter(|(_, on)| **on)
            .map(|((pitch, note), _)| (*pitch, note.string()))
            .collect();
        let all = goes_on.iter().all(|t| *t);
        let chord = notes.len() > 1;
        let mut out = String::new();
        if chord {
            out.push('[');
        }
        for (i, (pitch, note)) in notes.iter().enumerate() {
            for mark in self.note_marks(note, strings[i], beat.grace.is_some(), here) {
                out.push_str(&marks::text(mark).unwrap_or_default());
            }
            let Some(written) = written(*pitch, part.staff.transposition, clef) else {
                self.log
                    .lost("notes too high or too low to be written are left out", here);
                continue;
            };
            let usual = pitch::automatic(written, key);
            let chosen = note.spelling.filter(|s| s.spells(written));
            let spelling: Spelling = if part.track.instrument.percussion {
                pitch::automatic(written, KeySignature::default())
            } else {
                chosen.unwrap_or(usual)
            };
            let letter = Letter::of(written, spelling);
            out.push_str(state.accidentals.sign(letter, spelling.alter));
            out.push_str(&letter.text());
            if goes_on[i] && !all {
                out.push('-');
            }
        }
        if chord {
            out.push(']');
        }
        if all {
            out.push('-');
        }
        out
    }

    /// The string of each note, where the reader would put it on another.
    fn strings(
        &self,
        part: &Part<'_>,
        notes: &[(Pitch, &Note)],
        tied: &[(Pitch, Option<u8>)],
    ) -> Vec<Option<u8>> {
        if !has_strings(part) {
            return vec![None; notes.len()];
        }
        let (tuning, capo) = (&part.staff.tuning, i32::from(part.staff.capo));
        let mut out: Vec<Option<u8>> = vec![None; notes.len()];
        // Naming one string frees or takes others, so what the reader makes of
        // the names so far is looked at again until all of it is right.
        for _ in 0..notes.len() {
            // A tied note stays on its string.
            let mut tied = tied.to_vec();
            let mut read: Vec<Note> = notes
                .iter()
                .zip(&out)
                .map(|((pitch, note), named)| {
                    let same = |(p, s): &(Pitch, Option<u8>)| p == pitch && s == named;
                    let from = tied.iter().position(|t| named.is_some() && same(t));
                    let from = from.or_else(|| tied.iter().position(|(p, _)| p == pitch));
                    let held = from.and_then(|at| tied.remove(at).1);
                    let place = match named.or(held) {
                        Some(string) if Some(string) == note.string() => note.place,
                        Some(string) => NotePlace::Fretted { string, fret: 0 },
                        None => NotePlace::Pitched(*pitch),
                    };
                    Note {
                        place,
                        ..Note::fretted(1, 0)
                    }
                })
                .collect();
            lay_on_strings(&mut read, tuning, capo);
            let wrong = read.iter().zip(notes).position(|(read, (_, note))| {
                note.string().is_some() && read.string() != note.string()
            });
            let Some(wrong) = wrong else {
                break;
            };
            out[wrong] = notes[wrong].1.string();
        }
        out
    }

    /// The marks of a single note.
    fn note_marks(
        &mut self,
        note: &Note,
        string: Option<u8>,
        grace: bool,
        here: &str,
    ) -> Vec<Mark> {
        let effects = &note.effects;
        let mut out: Vec<Mark> = Vec::new();
        if effects.staccato {
            out.push(Mark::Staccato);
        }
        match effects.accent {
            Some(Accent::Normal) => out.push(Mark::Accent(Accent::Normal)),
            Some(Accent::Heavy) => out.push(Mark::Accent(Accent::Heavy)),
            None => {}
        }
        out.extend(effects.ornament.map(Mark::Ornament));
        out.extend(effects.trill.filter(|_| !grace).map(|_| Mark::Trill));
        out.extend(effects.left_finger.filter(|f| *f <= 4).map(Mark::Finger));
        if effects.dead {
            out.push(Mark::Muted);
        }
        match effects.tremolo_picking {
            Some(speed) if marks::text(Mark::Tremolo(speed)).is_some() => {
                out.push(Mark::Tremolo(speed));
            }
            Some(_) => {
                out.push(Mark::Tremolo(NoteValue::ThirtySecond));
                self.log
                    .note("very fast tremolo picking is in thirty-seconds", here);
            }
            None => {}
        }
        let mut lost = |lost: bool, what: &str| {
            if lost {
                self.log.lost(format!("{what} are left out"), here);
            }
        };
        for slide in &effects.slides {
            match slide {
                Slide::InFromBelow => out.push(Mark::SlideIn),
                _ => lost(true, "slides, but for those into a note from below,"),
            }
        }
        let fretted = matches!(note.place, NotePlace::Fretted { fret: 1.., .. });
        match effects.harmonic {
            Some(Harmonic::Natural) if fretted && string.is_none() => {
                // The circle is a harmonic only on a note whose string is
                // known not to be open.
                out.push(Mark::Open);
                out.extend(note.string().filter(|s| *s <= 9).map(Mark::OnString));
            }
            Some(Harmonic::Natural) if fretted => out.push(Mark::Open),
            Some(_) => lost(true, "harmonics, but for natural ones,"),
            None => {}
        }
        match string {
            Some(string) if string <= 9 => out.push(Mark::OnString(string)),
            Some(_) => lost(true, "strings past the ninth"),
            None => {}
        }
        lost(effects.bend.is_some(), "bends");
        lost(effects.vibrato.is_some(), "vibratos");
        lost(effects.palm_mute, "palm mutes");
        lost(effects.let_ring, "let-ring marks");
        lost(effects.right_finger.is_some(), "fingers of the right hand");
        lost(effects.left_hand_tap, "taps");
        lost(effects.string_number, "string numbers on the staff");
        out
    }

    /// Writes how loud notes are where it changes.
    fn dynamics(&mut self, beat: &Beat, state: &mut State, marks: &mut Vec<Mark>, here: &str) {
        let notes = beat.notes.first().map(|n| n.dynamic);
        if beat.notes.iter().any(|n| Some(n.dynamic) != notes) {
            self.log
                .lost("the notes of a chord are as loud as its first", here);
        }
        let marked = beat.effects.dynamic.filter(|d| state.marked != Some(*d));
        let changed = notes.filter(|d| *d != state.dynamic);
        let Some(dynamic) = notes.filter(|_| marked.is_some()).or(changed).or(marked) else {
            return;
        };
        state.dynamic = dynamic;
        state.marked = Some(dynamic);
        marks.push(Mark::Dynamic(dynamic));
    }

    /// The marks of a beat as a whole.
    fn beat_marks(&mut self, beat: &Beat, marks: &mut Vec<Mark>, here: &str) {
        let effects = &beat.effects;
        marks.extend(effects.pick_stroke.map(Mark::Pick));
        marks.extend(effects.pedal.map(Mark::Pedal));
        if let Some(direction) = effects.arpeggio {
            marks.push(Mark::Arpeggio);
            if direction == StrokeDirection::Down {
                self.log.note("arpeggios have no direction", here);
            }
        }
        let own = beat
            .notes
            .iter()
            .any(|n| n.effects.tremolo_picking.is_some());
        if let Some(speed) = effects.tremolo_picking.filter(|_| !own) {
            let speed = if marks::text(Mark::Tremolo(speed)).is_some() {
                speed
            } else {
                NoteValue::ThirtySecond
            };
            marks.push(Mark::Tremolo(speed));
        }
    }

    /// Effects of a beat that ABC has no sign for.
    fn effects(&mut self, effects: &BeatEffects, here: &str) {
        let mut lost = |lost: bool, what: &str| {
            if lost {
                self.log.lost(format!("{what} are left out"), here);
            }
        };
        lost(effects.stroke.is_some(), "strums");
        lost(effects.whammy.is_some(), "whammy bar moves");
        lost(effects.technique.is_some(), "taps, slaps and pops");
        lost(effects.fade.is_some(), "fades");
        lost(effects.bridge_vibrato.is_some(), "vibratos");
        lost(effects.let_ring, "let-ring marks");
        lost(effects.wah.is_some(), "wah-wah marks");
        lost(effects.rasgueado.is_some(), "rasgueados");
        lost(effects.golpe.is_some(), "golpes");
        lost(effects.pick_scrape.is_some(), "pick scrapes");
        lost(effects.dead_slap, "dead slaps");
    }

    fn beat_losses(&mut self, beat: &Beat, here: &str) {
        if beat.barre.is_some() {
            self.log.lost("barres are left out", here);
        }
        if beat.slash {
            self.log.lost("slash note heads are plain ones", here);
        }
        if beat.ottava.is_some() {
            self.log.note(
                "ottava lines are left out, and notes written where they sound",
                here,
            );
        }
    }
}

/// A tuplet's sign: `(3`, or `(3:2:2` where it isn't three notes.
fn tuplet(group: Group, beats_in_bar: u8) -> String {
    let Tuplet { notes, in_time_of } = group.tuplet;
    let threes = beats_in_bar > 3 && beats_in_bar.is_multiple_of(3);
    let usual = match notes {
        2 | 4 | 8 => 3,
        3 | 6 => 2,
        _ if threes => 3,
        _ => 2,
    };
    let count = usize::from(notes) == group.beats;
    if usual == in_time_of && count && notes < 10 {
        format!("({notes}")
    } else if count {
        format!("({notes}:{in_time_of}")
    } else {
        format!("({notes}:{in_time_of}:{}", group.beats)
    }
}

/// Where each beat starts, in whole notes from the start of the bar.
fn onsets(beats: &[Beat]) -> Vec<Ratio> {
    let mut at = Ratio::ZERO;
    let mut out = Vec::with_capacity(beats.len());
    for beat in beats {
        out.push(at);
        if beat.grace.is_none() {
            let length = beat.duration.length();
            at = length.and_then(|l| at.checked_add(l)).unwrap_or(at);
        }
    }
    out
}

/// Whether beats `a` and `b`, neighbours, are written without a space: they
/// share a beam.
fn joined(
    time: oxiguitar_model::TimeSignature,
    beats: &[Beat],
    starts: &[Ratio],
    a: usize,
    b: usize,
) -> bool {
    let beamed = |b: &Beat| b.kind == BeatKind::Notes && b.duration.value >= NoteValue::Eighth;
    if !beamed(&beats[a]) || !beamed(&beats[b]) {
        return false;
    }
    match beats[a].beaming {
        Beaming::Force => true,
        Beaming::Break => false,
        Beaming::Automatic | Beaming::BreakSecondary => {
            bars::share_beam(time, starts[a], starts[b])
        }
    }
}

/// The beat of the same voice after beat `at` of bar `bar`, grace notes
/// passed over. A bar with nothing in it ends what goes on.
fn next_beat<'a>(part: &Part<'a>, bar: usize, at: usize) -> Option<&'a Beat> {
    let voice = |bar: usize| {
        let voices = part.staff.bars.get(bar).map(|b| &b.voices);
        voices.and_then(|v| v.get(part.voice)).map(|v| &v.beats[..])
    };
    let mut rest = voice(bar)?.get(at + 1..)?.iter();
    if let Some(beat) = rest.find(|b| b.grace.is_none()) {
        return Some(beat);
    }
    let next = voice(bar + 1)?;
    let heard = next.iter().any(|b| b.kind != BeatKind::Empty);
    next.iter().find(|b| heard && b.grace.is_none())
}

/// A duration without its tuplets.
trait Dotted {
    fn dotted_length(&self) -> Ratio;
}

impl Dotted for oxiguitar_model::Duration {
    fn dotted_length(&self) -> Ratio {
        let plain = oxiguitar_model::Duration {
            value: self.value,
            dots: self.dots,
            tuplets: Vec::new(),
        };
        plain.length().unwrap_or_else(|| self.value.length())
    }
}
