// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The voices of a song as a score's tracks and bars.

use oxiguitar_model::tuning::{Pattern, tuning};
use oxiguitar_model::{
    Bar, Beaming, Beat, BeatKind, ChordDiagram, Clef, Duration, Fermata, FermataKind, Instrument,
    KeySignature, LyricLine, MasterBar, Mix, Note, NotePlace, NoteValue, Pitch, Ratio, Score,
    Staff, TempoChange, TimeSignature, Track, Trill,
};

use super::{RawBar, RawBeat, Reader, Settings, Tempo, Voice};
use crate::lyrics::{self, Syllable};
use crate::{Imported, bars, length, log};

/// The most voices a staff has.
const VOICES: usize = 4;

/// A trill as it is read, at the speed OxiGuitar gives new ones. Its fret waits
/// until the note has a string.
pub(super) const TRILL: Trill = Trill {
    fret: 0,
    speed: NoteValue::ThirtySecond,
};

pub(super) fn finish(mut reader: Reader) -> Imported {
    // A song without music has a bar to write some in.
    if reader.voices.iter().all(|v| v.bars.is_empty()) {
        reader.silent_bars(false, 1);
    }
    let mut voices = std::mem::take(&mut reader.voices);
    let grouping = group(&voices, reader.grouping.as_deref());
    if grouping.iter().all(|staves| staves.len() == 1) {
        read_as_guitars(&mut voices);
    }
    let count = voices.iter().map(|v| v.bars.len()).max().unwrap_or(0);
    let mut score = Score {
        info: std::mem::take(&mut reader.info),
        ..super::empty_score()
    };
    if let Some(tempo) = reader.tempo.take() {
        score.initial_tempo = tempo.bpm.unwrap_or(score.initial_tempo);
        score.tempo_label = tempo.label;
    } else {
        reader.hidden.tempo = true;
    }
    // In the order of the score, so that the first voice speaks for the bars
    // all of them share.
    let order: Vec<&Voice> = grouping
        .iter()
        .flatten()
        .flatten()
        .map(|at| &voices[*at])
        .collect();
    score.master_bars = (0..count).map(|bar| master(&order, bar)).collect();
    join_bars(&mut score.master_bars);
    let alone = grouping.len() == 1;
    for (at, staves) in grouping.iter().enumerate() {
        let staves: Vec<Vec<&Voice>> = staves
            .iter()
            .map(|staff| staff.iter().map(|v| &voices[*v]).collect())
            .collect();
        let track = track(&mut reader, &staves, count, at, alone);
        score.tracks.push(track);
    }
    place_marks(&mut score, &order);
    guess_meter(&mut score, &order);
    for bar in 0..count {
        if bars::is_part(&score, bar) {
            score.master_bars[bar].free_time = true;
        }
    }
    Imported {
        score,
        hidden: reader.hidden,
        log: reader.log.into_entries(),
    }
}

/// Most tunes say nothing about who plays them, and are written where a fiddle
/// or a flute plays. A guitarist reads the same notes an octave lower, in the
/// first positions; at the fiddle's pitch they are past the twelfth fret. So
/// a song that names no instrument is a guitar's, if a guitar can play all of
/// it that way.
fn read_as_guitars(voices: &mut [Voice]) {
    let plain = |v: &Voice| {
        let s = &v.settings;
        let clefs = v.bars.iter().map(|b| b.clef).chain([s.clef]);
        s.program.is_none()
            && s.strings.is_none()
            && !s.percussion
            && s.written() == s.sounds()
            && clefs.flatten().all(|c| c == Clef::Treble)
    };
    let playable = |note: &Note| match note.place {
        NotePlace::Pitched(pitch) => (52..=88).contains(&pitch.0),
        NotePlace::Fretted { .. } => false,
    };
    if !voices.iter().all(|v| plain(v) && notes(v).all(playable)) {
        return;
    }
    for voice in voices {
        voice.settings.clef = Some(Clef::Treble8vb);
        voice.settings.clef_octave = -1;
        for bar in &mut voice.bars {
            bar.clef = Some(Clef::Treble8vb);
            let beats = bar.layers.iter_mut().flatten();
            for note in beats.flat_map(|b| &mut b.beat.notes) {
                if let NotePlace::Pitched(pitch) = &mut note.place {
                    pitch.0 -= 12;
                }
            }
        }
    }
}

fn notes(voice: &Voice) -> impl Iterator<Item = &Note> {
    let beats = voice.bars.iter().flat_map(|b| b.layers.iter().flatten());
    beats.flat_map(|b| &b.beat.notes)
}

/// The voices as tracks of staves: those in round brackets share a staff,
/// those in braces are the staves of one instrument. A voice that `%%score`
/// doesn't name comes after the others, so that no music goes missing.
fn group(voices: &[Voice], score: Option<&str>) -> Vec<Vec<Vec<usize>>> {
    let mut left: Vec<usize> = (0..voices.len()).collect();
    // Voices that are only declared have nothing to show.
    left.retain(|v| !voices[*v].bars.is_empty());
    let mut out: Vec<Vec<Vec<usize>>> = Vec::new();
    let (mut in_staff, mut in_track) = (false, false);
    let mut new_staff = true;
    let mut new_track = true;
    let spaced: String = score
        .unwrap_or_default()
        .chars()
        .flat_map(|c| {
            let sign = "(){}[]|*".contains(c);
            [sign.then_some(' '), Some(c), sign.then_some(' ')]
        })
        .flatten()
        .collect();
    for word in spaced.split_whitespace() {
        match word {
            "(" => (in_staff, new_staff) = (true, true),
            ")" => in_staff = false,
            "{" => (in_track, new_track) = (true, true),
            "}" => in_track = false,
            "[" | "]" | "|" | "*" => {}
            id => {
                let Some(at) = left.iter().position(|v| voices[*v].id == id) else {
                    continue;
                };
                let voice = left.remove(at);
                if new_track || out.is_empty() {
                    out.push(Vec::new());
                    new_staff = true;
                }
                if let Some(track) = out.last_mut() {
                    if new_staff || track.is_empty() {
                        track.push(Vec::new());
                    }
                    if let Some(staff) = track.last_mut() {
                        staff.push(voice);
                    }
                }
                new_staff = !in_staff;
                new_track = !in_track && !in_staff;
            }
        }
        if word == ")" {
            new_staff = true;
            new_track = !in_track;
        }
    }
    out.extend(left.into_iter().map(|v| vec![vec![v]]));
    if out.is_empty() && !voices.is_empty() {
        out.push(vec![vec![0]]);
    }
    out
}

/// What the voices say about bar `bar`: its meter and key are the first
/// one's, repeats and the like anyone's.
fn master(voices: &[&Voice], bar: usize) -> MasterBar {
    let mut out = MasterBar::default();
    let all: Vec<&RawBar> = voices.iter().filter_map(|v| v.bars.get(bar)).collect();
    if let Some(first) = all.first() {
        out.time_signature = first.meter.signature.unwrap_or(TimeSignature::COMMON);
        out.free_time = first.meter.free;
        out.key_signature = first.key;
    }
    for raw in all {
        out.repeat_start |= raw.repeat_start;
        out.repeat_end = out.repeat_end.max(raw.repeat_end);
        out.alternate_endings |= raw.endings;
        out.double_bar |= raw.double;
        if out.marker.is_none() {
            out.marker.clone_from(&raw.marker);
        }
        for direction in &raw.directions {
            if !out.directions.contains(direction) {
                out.directions.push(*direction);
            }
        }
    }
    out
}

/// What bars say to each other: how often a part with endings is played, and
/// where one without a `|:` starts.
fn join_bars(masters: &mut [MasterBar]) {
    let count = masters.len();
    // Every ending is played: the third needs three times.
    let mut at = 0;
    while at < count {
        let mut end = at;
        let mut highest = 0;
        while end < count && masters[end].alternate_endings != 0 {
            let endings = masters[end].alternate_endings;
            highest = highest.max(16 - endings.leading_zeros());
            end += 1;
        }
        for master in &mut masters[at..end] {
            if let Some(times) = &mut master.repeat_end {
                *times = (*times).max(u8::try_from(highest).unwrap_or(2));
            }
        }
        at = end + 1;
    }
    // Without a |: the music goes back to the last double bar line, the last
    // repeat or the start (standard, 4.8). OxiGuitar knows the last two.
    let mut since: Option<usize> = None;
    let mut opened = false;
    for bar in 0..count {
        opened |= masters[bar].repeat_start;
        if masters[bar].repeat_end.is_some() {
            if let Some(start) = since.filter(|_| !opened) {
                masters[start].repeat_start = true;
            }
            // The part may have more endings, each with its own sign.
            opened = masters
                .get(bar + 1)
                .is_some_and(|m| m.alternate_endings != 0);
            since = None;
        } else if masters[bar].double_bar && bar + 1 < count {
            since = Some(bar + 1);
        }
    }
    for bar in 0..count {
        let next_repeats = masters.get(bar + 1).is_some_and(|m| m.repeat_start);
        let last = bar + 1 == count;
        // The end of the song and repeats have thick lines already.
        if last || next_repeats || masters[bar].repeat_end.is_some() {
            masters[bar].double_bar = false;
        }
    }
}

/// A track of the voices of its staves.
fn track(
    reader: &mut Reader,
    staves: &[Vec<&Voice>],
    count: usize,
    at: usize,
    alone: bool,
) -> Track {
    let first = staves.iter().flatten().next();
    let settings = first.map(|v| v.settings.clone()).unwrap_or_default();
    let id = first.map_or("", |v| v.id.as_str());
    let strings = staves
        .iter()
        .flatten()
        .find_map(|v| open_strings(&v.settings));
    let instrument = instrument(&settings, staves, strings.as_deref());
    let mut out = Track {
        name: match &settings.name {
            // A song of several voices has at least the words it tells them
            // apart by.
            name if name.is_empty() && !alone && id.contains(char::is_alphabetic) => id.to_owned(),
            name => name.clone(),
        },
        short_name: settings.short_name.clone(),
        instrument,
        mix: Mix {
            volume: settings
                .volume
                .map_or(Mix::default().volume, |v| f32::from(v) / 127.0),
            pan: settings
                .pan
                .map_or(0.0, |p| ((f32::from(p) - 64.0) / 63.0).max(-1.0)),
            ..Mix::default()
        },
        ..Track::default()
    };
    for (i, voices) in staves.iter().enumerate() {
        let settings = voices.first().map(|v| &v.settings).unwrap_or(&settings);
        let tuning = if instrument.percussion {
            Vec::new()
        } else {
            let own = open_strings(settings).or_else(|| strings.clone());
            own.unwrap_or_else(|| usual_strings(instrument))
        };
        let shown = settings.strings.is_some() || settings.only_tablature;
        let mut staff = Staff {
            capo: settings.capo,
            show_standard: !settings.only_tablature,
            show_tablature: !tuning.is_empty() && (shown || instrument.is_fretted()),
            tuning,
            transposition: transposition(settings),
            ..Staff::default()
        };
        for bar in 0..count {
            let mut filled = fill(reader, &mut out.chords, voices, bar, at);
            // A percussion clef, but another channel than the drums'.
            if filled.clef == Clef::Neutral && !instrument.percussion {
                filled.clef = Clef::Treble;
            }
            staff.bars.push(filled);
        }
        trills(reader, &mut staff, voices, at);
        out.staves.push(staff);
        for (j, voice) in voices.iter().enumerate() {
            if (i, j) == (0, 0) {
                out.lyrics = words(reader, voice, at);
            } else if voice.verses.iter().flatten().any(|s| !s.text.is_empty()) {
                let here = log::place(0, at);
                reader.log.lost(
                    "lyrics of other voices than a track's first are left out",
                    here,
                );
            }
        }
    }
    out
}

/// The strings a voice names, highest first, without the capo.
pub(super) fn open_strings(settings: &Settings) -> Option<Vec<Pitch>> {
    let sounds = settings.sounds();
    let strings = settings.strings.as_ref()?.iter().rev();
    strings
        .map(|s| {
            u8::try_from(s + sounds)
                .ok()
                .filter(|p| *p < 128)
                .map(Pitch)
        })
        .collect()
}

fn usual_strings(instrument: Instrument) -> Vec<Pitch> {
    if instrument.is_bass() && instrument.is_fretted() {
        tuning(Pattern::Standard, 4, 4, true).unwrap_or_default()
    } else if instrument.is_fretted() {
        Staff::standard_guitar_tuning()
    } else {
        Vec::new()
    }
}

/// Semitones from the sound to the notes on the staff, without the octave
/// that a clef with an 8 below shows by itself.
fn transposition(settings: &Settings) -> i8 {
    let clef = if matches!(settings.clef, Some(Clef::Treble8vb | Clef::Bass8vb)) {
        12
    } else {
        0
    };
    i8::try_from(settings.written() - settings.sounds() - clef).unwrap_or(0)
}

/// What plays the track: what the text says, or else a guitar where a guitar
/// can play it, a bass where a bass can, and a piano for the rest.
fn instrument(
    settings: &Settings,
    staves: &[Vec<&Voice>],
    strings: Option<&[Pitch]>,
) -> Instrument {
    let voices = || staves.iter().flatten();
    if voices().any(|v| v.settings.percussion) {
        return Instrument {
            midi_program: settings.program.unwrap_or(0),
            percussion: true,
        };
    }
    let of = |midi_program| Instrument {
        midi_program,
        percussion: false,
    };
    if let Some(program) = voices().find_map(|v| v.settings.program) {
        return of(program);
    }
    let (guitar, bass, piano) = (of(25), of(33), of(0));
    if let Some(strings) = strings {
        let lowest = strings.last().map_or(40, |p| p.0);
        return if strings.len() < 6 && lowest < 35 {
            bass
        } else {
            guitar
        };
    }
    let sounds = voices()
        .flat_map(|v| notes(v))
        .filter_map(|n| match n.place {
            NotePlace::Pitched(pitch) => Some(pitch.0),
            NotePlace::Fretted { .. } => None,
        });
    let (low, high) = sounds.fold((127, 0), |(l, h), p| (p.min(l), p.max(h)));
    if staves.len() > 1 {
        piano
    } else if low >= 40 && high <= 88 {
        guitar
    } else if low >= 28 && high <= 67 {
        bass
    } else if low > high {
        guitar
    } else {
        piano
    }
}

/// Bar `bar` of a staff.
fn fill(
    reader: &mut Reader,
    chords: &mut Vec<ChordDiagram>,
    voices: &[&Voice],
    bar: usize,
    track: usize,
) -> Bar {
    let here = log::place(bar, track);
    let mut out = Bar {
        clef: Clef::Treble,
        voices: Vec::new(),
        ..Bar::default()
    };
    let raws: Vec<Option<&RawBar>> = voices.iter().map(|v| v.bars.get(bar)).collect();
    // A bar this voice doesn't reach has the clef it ended with.
    let last = voices
        .first()
        .and_then(|v| v.bars.last().and_then(|b| b.clef));
    let clef = raws.first().copied().flatten().map_or(last, |b| b.clef);
    out.clef = clef.unwrap_or(Clef::Treble);
    let time = raws.iter().flatten().next();
    let time = time.and_then(|b| b.meter.signature);
    for (i, raw) in raws.iter().enumerate() {
        let layers = raw.map_or(&[][..], |b| &b.layers[..]);
        for (j, layer) in layers.iter().enumerate() {
            let voice = beats(reader, chords, layer, &here, time);
            // The first voice of each `V:` keeps its place where it is
            // silent, so that it is the same voice in every bar.
            if j > 0 && bars::is_silent(&voice) {
                continue;
            }
            if out.voices.len() == VOICES {
                reader
                    .log
                    .lost("voices past the fourth of a staff are left out", &here);
                continue;
            }
            out.voices.push(voice);
        }
        if layers.is_empty() && i < VOICES {
            out.voices.push(oxiguitar_model::Voice::default());
        }
    }
    let alone = out.voices.iter().all(bars::is_silent);
    for (i, voice) in out.voices.iter_mut().enumerate() {
        // Placeholders alone say nothing that an empty voice doesn't.
        let free = raws.iter().flatten().any(|b| b.meter.free);
        if bars::is_silent(voice) && !(alone && free && i == 0) {
            voice.beats.clear();
        }
    }
    while out.voices.len() > 1 && out.voices.last().is_some_and(|v| v.beats.is_empty()) {
        out.voices.pop();
    }
    if out.voices.is_empty() {
        out.voices.push(oxiguitar_model::Voice::default());
    }
    out
}

/// A layer as the beats of a voice: a length that no note has becomes several,
/// tied.
fn beats(
    reader: &mut Reader,
    chords: &mut Vec<ChordDiagram>,
    layer: &[RawBeat],
    here: &str,
    time: Option<TimeSignature>,
) -> oxiguitar_model::Voice {
    let mut out: Vec<Beat> = Vec::with_capacity(layer.len());
    let mut position = Ratio::ZERO;
    // The last beat that can have a beam to this one, and where it starts.
    let mut previous: Option<(usize, Ratio)> = None;
    for raw in layer {
        let start = position;
        let Some(durations) = length::durations(raw.length) else {
            reader.log.lost(
                "notes of a length that no note value has are left out",
                here,
            );
            continue;
        };
        let mut beat = raw.beat.clone();
        // From the highest, as OxiGuitar has the notes of a chord.
        beat.notes.sort_by_key(|n| match n.place {
            NotePlace::Fretted { string, .. } => (0, string),
            NotePlace::Pitched(pitch) => (1, 127 - pitch.0.min(127)),
        });
        if let Some(chord) = &raw.chord {
            beat.chord = Some(chord_named(chords, chord));
        }
        for (i, duration) in durations.into_iter().enumerate() {
            let duration = Duration {
                tuplets: raw.tuplet.into_iter().chain(duration.tuplets).collect(),
                ..duration
            };
            let length = duration.length();
            let piece = if i == 0 {
                Beat {
                    duration,
                    ..beat.clone()
                }
            } else {
                held(&beat, duration)
            };
            if piece.grace.is_none() {
                position = length
                    .and_then(|l| position.checked_add(l))
                    .unwrap_or(position);
            }
            out.push(piece);
        }
        let first = out.len() - 1;
        if raw.beat.grace.is_some() {
            continue;
        }
        let beamed = |b: &Beat| b.kind == BeatKind::Notes && b.duration.value >= NoteValue::Eighth;
        if let Some((last, at)) = previous
            && beamed(&out[last])
            && beamed(&out[first])
        {
            // A beam that is as it would be anyway needs no word.
            let time = time.unwrap_or(TimeSignature::COMMON);
            let usual = bars::share_beam(time, at, start);
            out[last].beaming = match (raw.apart, usual) {
                (true, true) => Beaming::Break,
                (false, false) => Beaming::Force,
                _ => Beaming::Automatic,
            };
        }
        previous = Some((first, start));
    }
    oxiguitar_model::Voice { beats: out }
}

/// The part of a long beat that goes on: tied, and nothing starts there.
fn held(beat: &Beat, duration: Duration) -> Beat {
    let notes = beat.notes.iter().map(|n| Note {
        place: n.place,
        tie: true,
        dynamic: n.dynamic,
        spelling: n.spelling,
        ..Note::fretted(1, 0)
    });
    Beat {
        kind: beat.kind,
        duration,
        notes: notes.collect(),
        slur: beat.slur,
        hairpin: beat.hairpin,
        ..Beat::default()
    }
}

/// The place of a chord in the track's list, which it joins if it is new.
fn chord_named(chords: &mut Vec<ChordDiagram>, name: &str) -> usize {
    let there = chords.iter().position(|c| c.name == name);
    there.unwrap_or_else(|| {
        chords.push(ChordDiagram {
            name: name.to_owned(),
            ..ChordDiagram::default()
        });
        chords.len() - 1
    })
}

/// Puts the notes of a beat that have no string of their own on one: from the
/// lowest, the string that gives the lowest fret and is still free. It is
/// abc2svg's rule, and the writer names a string only where it gives another
/// one.
pub(crate) fn lay_on_strings(notes: &mut [Note], tuning: &[Pitch], capo: i32) {
    let mut taken: Vec<u8> = notes.iter().filter_map(Note::string).collect();
    let mut order: Vec<(u8, usize)> = notes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| match n.place {
            NotePlace::Pitched(pitch) => Some((pitch.0, i)),
            NotePlace::Fretted { .. } => None,
        })
        .collect();
    order.sort_unstable();
    for (sound, at) in order {
        let strings = (1u8..).zip(tuning);
        let frets = strings
            .filter(|(s, _)| !taken.contains(s))
            .filter_map(|(s, open)| {
                let fret = i32::from(sound) - i32::from(open.0) - capo;
                u8::try_from(fret).ok().map(|fret| (fret, s))
            });
        if let Some((fret, string)) = frets.min().filter(|(fret, _)| *fret <= 36) {
            taken.push(string);
            notes[at].place = NotePlace::Fretted { string, fret };
        }
    }
}

/// The lyrics of a voice.
fn words(reader: &mut Reader, voice: &Voice, track: usize) -> Vec<LyricLine> {
    if voice.verses.is_empty() {
        return Vec::new();
    }
    // Every note lyrics can be on, in both ways of counting: a long note is
    // several beats here, of which only the first is one to ABC.
    let mut notes: Vec<(usize, bool)> = Vec::with_capacity(voice.sung.len());
    for (bar, raw) in voice.bars.iter().enumerate() {
        let layer = raw.layers.first().into_iter().flatten();
        for beat in layer.filter(|b| lyrics::sings(&b.beat)) {
            if length::durations(beat.length).is_some() {
                notes.push((bar, oxiguitar_model::lyrics::is_sung(&beat.beat)));
            } else {
                notes.push((bar, false));
            }
        }
    }
    let mut out = Vec::new();
    for verse in &voice.verses {
        let on = notes.iter().zip(verse);
        let mut kept: Vec<(usize, Syllable)> = Vec::new();
        for ((bar, struck), syllable) in on {
            if *struck {
                kept.push((*bar, syllable.clone()));
            } else if !syllable.text.is_empty() {
                let here = log::place(*bar, track);
                reader
                    .log
                    .lost("syllables on tied notes are left out", here);
            }
        }
        // It starts in the bar of its first syllable.
        let Some(start_bar) = kept.iter().find(|(_, s)| !s.text.is_empty()).map(|k| k.0) else {
            continue;
        };
        let text: Vec<Syllable> = kept
            .into_iter()
            .filter(|(bar, _)| *bar >= start_bar)
            .map(|(_, s)| s)
            .collect();
        out.push(LyricLine {
            start_bar,
            text: lyrics::as_text(&text),
        });
    }
    out
}

/// Puts what happens inside bars at its place: tempos and fermatas are the
/// bar's.
fn place_marks(score: &mut Score, voices: &[&Voice]) {
    let mut bpm = score.initial_tempo;
    for bar in 0..score.master_bars.len() {
        for voice in voices {
            let Some(raw) = voice.bars.get(bar) else {
                continue;
            };
            let starts: Vec<Vec<Ratio>> = raw.layers.iter().map(|l| onsets(l)).collect();
            let master = &mut score.master_bars[bar];
            for (layer, at, tempo) in &raw.tempos {
                let at = starts.get(*layer).and_then(|s| s.get(*at).or(s.last()));
                let position = at.copied().unwrap_or(Ratio::ZERO);
                if master.tempo_changes.iter().any(|c| c.position == position) {
                    // Every voice says it again, as the standard asks.
                    continue;
                }
                let Tempo { bpm: new, label } = tempo;
                bpm = new.unwrap_or(bpm);
                master.tempo_changes.push(TempoChange {
                    position,
                    bpm,
                    label: label.clone(),
                    linear: false,
                });
            }
            for (layer, starts) in raw.layers.iter().zip(&starts) {
                for (beat, position) in layer.iter().zip(starts).filter(|(b, _)| b.fermata) {
                    let there = master.fermatas.iter().any(|f| f.position == *position);
                    if !there && beat.beat.grace.is_none() {
                        master.fermatas.push(Fermata {
                            position: *position,
                            kind: FermataKind::Medium,
                            length: 0.0,
                        });
                    }
                }
            }
        }
        let master = &mut score.master_bars[bar];
        master.tempo_changes.sort_by_key(|c| c.position);
        master.fermatas.sort_by_key(|f| f.position);
    }
}

/// Where each beat of a layer starts, and where the last one ends.
fn onsets(layer: &[RawBeat]) -> Vec<Ratio> {
    let mut at = Ratio::ZERO;
    let mut out = Vec::with_capacity(layer.len() + 1);
    for raw in layer {
        out.push(at);
        let factor = raw.tuplet.map_or(Some(Ratio::ONE), |t| t.factor());
        let length = factor.and_then(|f| raw.length.checked_mul(f));
        if raw.beat.grace.is_none() && length::durations(raw.length).is_some() {
            at = length.and_then(|l| at.checked_add(l)).unwrap_or(at);
        }
    }
    out.push(at);
    out
}

/// A song that never says its meter has no bar to measure against, but the
/// page shows one: the one most of its bars have.
fn guess_meter(score: &mut Score, voices: &[&Voice]) {
    let says = |v: &&Voice| v.bars.iter().any(|b| b.meter.signature.is_some());
    if voices.iter().any(says) {
        return;
    }
    let mut lengths: Vec<(Ratio, usize)> = Vec::new();
    for bar in 0..score.master_bars.len() {
        let length = bars::length(score, bar);
        match lengths.iter_mut().find(|(l, _)| *l == length) {
            Some((_, times)) => *times += 1,
            None => lengths.push((length, 1)),
        }
    }
    let most = lengths.iter().max_by_key(|(_, times)| *times);
    let signature = most.and_then(|(length, _)| {
        // Quarters, or eighths where there is half a quarter left over.
        let denominator = length.denom().max(4);
        let numerator = length.numer() * (denominator / length.denom());
        let usable = (2..=16).contains(&numerator) && [4, 8, 16].contains(&denominator);
        usable.then_some(TimeSignature {
            numerator: u8::try_from(numerator).ok()?,
            denominator: u8::try_from(denominator).ok()?,
        })
    });
    for master in &mut score.master_bars {
        master.time_signature = signature.unwrap_or(TimeSignature::COMMON);
    }
}

/// Gives the trills of a staff their second note.
fn trills(reader: &mut Reader, staff: &mut Staff, voices: &[&Voice], track: usize) {
    let mut bars = std::mem::take(&mut staff.bars);
    for (at, bar) in bars.iter_mut().enumerate() {
        let raw = voices.first().and_then(|v| v.bars.get(at));
        let key = raw.map(|b| b.key).unwrap_or_default();
        let beats = bar.voices.iter_mut().flat_map(|v| &mut v.beats);
        for note in beats.flat_map(|b| &mut b.notes) {
            if note.effects.trill.is_some() && !trill(note, staff, key) {
                note.effects.trill = None;
                let here = log::place(at, track);
                reader
                    .log
                    .lost("trills on instruments without strings are left out", here);
            }
        }
    }
    staff.bars = bars;
}

/// A trill of a note with the step above it; false where it has no string.
fn trill(note: &mut Note, staff: &Staff, key: KeySignature) -> bool {
    if let NotePlace::Pitched(pitch) = note.place {
        // It needs a string: the one that gives the lowest fret, but not an
        // open one, which a finger would have to leave.
        let frets = (1u8..).zip(&staff.tuning).filter_map(|(string, open)| {
            let fret = i32::from(pitch.0) - i32::from(open.0) - i32::from(staff.capo);
            u8::try_from(fret)
                .ok()
                .filter(|f| *f > 0)
                .map(|f| (f, string))
        });
        let Some((fret, string)) = frets.min() else {
            return false;
        };
        note.place = NotePlace::Fretted { string, fret };
    }
    let NotePlace::Fretted { string, fret } = note.place else {
        return false;
    };
    let Some(sound) = staff.pitch_of(string, fret) else {
        return false;
    };
    let above = sound.step_in_key(key.fifths, true);
    note.effects.trill = Some(Trill {
        fret: fret + (above.0 - sound.0),
        ..TRILL
    });
    true
}
