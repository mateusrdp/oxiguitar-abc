// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Scores written as ABC and read back: what ABC holds comes back as it was,
//! what it can't hold is named, and the text is fit to read.

use oxiguitar_abc::{read, songs, write};
use oxiguitar_model::{
    Bar, Beat, BeatKind, Bend, ChordDiagram, Clef, Color, Duration, Dynamic, MasterBar, Note,
    NotePlace, NoteValue, Pitch, Ratio, Score, Staff, TempoChange, Track, TripletFeel, Tuplet,
    Voice,
};

const FIXTURES: [&str; 2] = [
    include_str!("../fixtures/songbook.abc"),
    include_str!("../fixtures/two-guitars.abc"),
];

fn beat(value: NoteValue, notes: &[(u8, u8)]) -> Beat {
    Beat {
        duration: Duration::new(value),
        notes: notes.iter().map(|&(s, f)| Note::fretted(s, f)).collect(),
        ..Beat::default()
    }
}

fn guitar(bars: Vec<Vec<Beat>>) -> Score {
    let bar = |beats| Bar {
        voices: vec![Voice { beats }],
        ..Bar::default()
    };
    Score {
        master_bars: vec![MasterBar::default(); bars.len()],
        tracks: vec![Track {
            name: "Guitar".to_owned(),
            staves: vec![Staff {
                tuning: Staff::standard_guitar_tuning(),
                bars: bars.into_iter().map(bar).collect(),
                ..Staff::default()
            }],
            ..Track::default()
        }],
        ..Score::new()
    }
}

/// The text after its header.
fn music(score: &Score) -> String {
    let text = write(score).text;
    let lines = text.lines().skip_while(|l| !l.starts_with("%%MIDI"));
    lines.skip(1).collect::<Vec<_>>().join("\n")
}

fn trip(score: &Score) -> Score {
    let back = read(&write(score).text, 0).unwrap();
    assert_eq!(back.log, []);
    back.score
}

/// The score with pitches for frets: a song that names no strings gets some
/// when it is written.
fn sounds(score: &Score) -> Score {
    let mut score = score.clone();
    for staff in score.tracks.iter_mut().flat_map(|t| &mut t.staves) {
        let strings = staff.clone();
        let voices = staff.bars.iter_mut().flat_map(|b| &mut b.voices);
        for note in voices.flat_map(|v| &mut v.beats).flat_map(|b| &mut b.notes) {
            if let NotePlace::Fretted { string, fret } = note.place {
                note.place = NotePlace::Pitched(strings.pitch_of(string, fret).unwrap());
            }
        }
    }
    score
}

#[test]
fn songs_come_back_as_they_were() {
    for text in FIXTURES {
        for i in 0..songs(text).len() {
            let song = read(text, i).unwrap().score;
            let written = write(&song);
            assert_eq!(written.losses, []);
            assert_eq!(songs(&written.text).len(), 1, "one song, never a songbook");
            let back = trip(&song);
            assert!(
                sounds(&back) == sounds(&song),
                "{} changes",
                song.info.title
            );
            // And the text itself settles at once.
            assert_eq!(write(&back).text, written.text);
        }
    }
}

#[test]
fn the_text_is_one_to_read() {
    let mut song = guitar(vec![
        vec![
            beat(NoteValue::Eighth, &[(3, 0)]),
            beat(NoteValue::Eighth, &[(3, 2)]),
            beat(NoteValue::Quarter, &[(1, 0), (2, 1)]),
            Beat {
                kind: BeatKind::Rest,
                ..beat(NoteValue::Half, &[])
            },
        ],
        vec![],
        vec![beat(NoteValue::Whole, &[(6, 0)])],
    ]);
    song.info.title = "100% \\ & more".to_owned();
    let text = write(&song).text;
    // Notes under one beam are written together, and lengths are few.
    assert_eq!(music(&song), "GA [ce]2 z4 | x8 | E,8 |]");
    for line in [
        "%abc-2.1",
        "X:1",
        "T:100\\% \\\\ & more",
        "M:4/4",
        "L:1/8",
        "V:1 name=\"Guitar\" clef=treble-8",
        "%%strtab E,A,DGBe",
        "K:C",
    ] {
        assert!(text.lines().any(|l| l == line), "no {line} in\n{text}");
    }
    assert_eq!(trip(&song).info.title, song.info.title);
}

/// A program that knows no strings plays the right notes, and one that does
/// is told a string only where it would take another.
#[test]
fn a_string_is_named_only_where_it_must_be() {
    let song = guitar(vec![vec![
        beat(NoteValue::Quarter, &[(3, 0)]),
        beat(NoteValue::Quarter, &[(4, 5)]),
        beat(NoteValue::Quarter, &[(2, 1), (3, 0), (4, 2)]),
        beat(NoteValue::Quarter, &[(2, 5), (3, 5)]),
    ]]);
    assert_eq!(music(&song), "G !4s!G [EGc] [!3s!c!2s!e] |]");
    let staff = |s: &Score| s.tracks[0].staves[0].bars.clone();
    let places = |s: &Score| -> Vec<Vec<NotePlace>> {
        let beats = staff(s)[0].voices[0].beats.clone();
        let sorted = |b: &Beat| {
            let mut all: Vec<_> = b.notes.iter().map(|n| n.place).collect();
            all.sort_by_key(|p| format!("{p:?}"));
            all
        };
        beats.iter().map(sorted).collect()
    };
    assert_eq!(places(&trip(&song)), places(&song));
}

#[test]
fn notes_longer_than_one_note_can_be() {
    let mut dotted = beat(NoteValue::Eighth, &[(1, 0)]);
    dotted.duration.dots = 1;
    let mut triplet = beat(NoteValue::Eighth, &[(1, 0)]);
    triplet.duration.tuplets = vec![Tuplet::TRIPLET];
    let song = guitar(vec![vec![
        dotted,
        beat(NoteValue::Sixteenth, &[(1, 2)]),
        triplet.clone(),
        triplet.clone(),
        triplet,
        beat(NoteValue::Half, &[(1, 0)]),
    ]]);
    assert_eq!(music(&song), "e3/2^f/ (3eee e4 |]");
    let lengths = |s: &Score| -> Vec<Ratio> {
        let beats = &s.tracks[0].staves[0].bars[0].voices[0].beats;
        beats.iter().map(|b| b.duration.length().unwrap()).collect()
    };
    assert_eq!(lengths(&trip(&song)), lengths(&song));
}

#[test]
fn empty_bars_and_songs_stay() {
    let song = guitar(vec![
        vec![],
        vec![beat(NoteValue::Whole, &[(1, 0)])],
        vec![],
    ]);
    assert_eq!(trip(&song).master_bars.len(), 3);
    assert_eq!(trip(&Score::new()).master_bars.len(), 1);
    let nothing = Score {
        tracks: Vec::new(),
        master_bars: Vec::new(),
        ..Score::new()
    };
    assert_eq!(trip(&nothing).tracks.len(), 1);
}

#[test]
fn dynamics_are_written_where_they_change() {
    let mut beats = vec![beat(NoteValue::Quarter, &[(1, 0)]); 4];
    for beat in &mut beats[..2] {
        beat.notes[0].dynamic = Dynamic::P;
    }
    let song = guitar(vec![beats]);
    assert_eq!(music(&song), "!p!e e !f!e e |]");
    let loud = |s: &Score| -> Vec<Dynamic> {
        let beats = &s.tracks[0].staves[0].bars[0].voices[0].beats;
        beats.iter().map(|b| b.notes[0].dynamic).collect()
    };
    assert_eq!(loud(&trip(&song)), loud(&song));
}

/// Programs differ in how far an accidental reaches: its own octave, or every
/// one. A sign stands wherever they would play different notes.
#[test]
fn accidentals_are_safe_in_either_reading() {
    let song = guitar(vec![vec![
        beat(NoteValue::Quarter, &[(6, 2)]),
        beat(NoteValue::Quarter, &[(4, 3)]),
        beat(NoteValue::Quarter, &[(1, 2)]),
        beat(NoteValue::Quarter, &[(6, 2)]),
    ]]);
    assert_eq!(music(&song), "^F, =F ^f F, |]");
}

#[test]
fn what_abc_lacks_is_named() {
    let mut chord = beat(NoteValue::Quarter, &[(1, 0), (2, 0)]);
    chord.notes[1].dynamic = Dynamic::PP;
    chord.notes[0].effects.bend = Some(Bend::default());
    chord.notes[0].effects.palm_mute = true;
    let mut song = guitar(vec![vec![chord]]);
    let bar = &mut song.master_bars[0];
    bar.tempo_changes = vec![TempoChange {
        position: Ratio::ZERO,
        bpm: 80.0,
        label: String::new(),
        linear: true,
    }];
    bar.bar_color = Some(Color::default());
    bar.triplet_feel = TripletFeel::Triplet8th;
    song.tracks[0].chords = vec![ChordDiagram {
        name: "Em".to_owned(),
        first_fret: 1,
        frets: vec![Some(0); 6],
    }];
    song.tracks[0].staves[0].bars[0].voices[0].beats[0].chord = Some(0);
    let losses = write(&song).losses;
    for lost in [
        "gradual tempo",
        "colours of bars",
        "triplet feel",
        "as loud as",
        "lose their diagrams",
        "bends",
        "palm mutes",
    ] {
        assert!(
            losses.iter().any(|l| l.lost && l.message.contains(lost)),
            "{lost} is not named in {losses:#?}"
        );
    }
}

/// In ABC a percussion clef makes a voice a drum's.
#[test]
fn notes_with_a_percussion_clef_stay_notes() {
    let mut song = guitar(vec![vec![beat(NoteValue::Whole, &[(3, 0)])]]);
    song.tracks[0].staves[0].bars[0].clef = Clef::Neutral;
    let back = trip(&song);
    assert!(!back.tracks[0].instrument.percussion);
    assert_eq!(back.tracks[0].staves[0].bars[0].clef, Clef::Treble);
    assert!(
        sounds(&back).tracks[0].staves[0].bars[0].voices
            == sounds(&song).tracks[0].staves[0].bars[0].voices
    );
}

/// A pitch without a string, in a track that has some.
#[test]
fn a_pitch_on_a_tablature_stays() {
    let mut low = beat(NoteValue::Whole, &[(1, 3)]);
    low.notes.push(Note {
        place: NotePlace::Pitched(Pitch(45)),
        ..Note::fretted(1, 0)
    });
    assert_eq!(music(&guitar(vec![vec![low]])), "[A,g]8 |]");
}
