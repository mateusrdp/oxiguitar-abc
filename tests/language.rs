// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! What ABC says and how it reads: the standard's own rules (2.1), and what
//! files and programs do where it is silent.

use oxiguitar_abc::{Listed, read, songs};
use oxiguitar_model::{
    Accent, Beat, BeatKind, Clef, Direction, Dynamic, GraceKind, Hairpin, NotePlace, NoteValue,
    Ornament, Pitch, Ratio, Score, StrokeDirection, TimeSignature,
};

fn score(text: &str) -> Score {
    let imported = read(text, 0).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_eq!(imported.log, [], "{text}");
    imported.score.check_structure().unwrap();
    imported.score
}

/// Music in C with eighths for a guitar that plays it as it is written.
fn tune(music: &str) -> Score {
    score(&format!(
        "X:1\nT:Test\nM:4/4\nL:1/8\n%%MIDI program 24\nK:C\n{music}\n"
    ))
}

/// The first voice of the first staff, all bars in a row.
fn beats(score: &Score) -> Vec<Beat> {
    let bars = &score.tracks[0].staves[0].bars;
    let voices = bars.iter().filter_map(|b| b.voices.first());
    voices.flat_map(|v| v.beats.clone()).collect()
}

fn pitch(score: &Score, track: usize, place: NotePlace) -> u8 {
    match place {
        NotePlace::Pitched(pitch) => pitch.0,
        NotePlace::Fretted { string, fret } => {
            let staff = &score.tracks[track].staves[0];
            staff.pitch_of(string, fret).unwrap().0
        }
    }
}

/// The sounding pitches of each beat, lowest first.
fn pitches(score: &Score) -> Vec<Vec<u8>> {
    let sounds = |b: &Beat| {
        let mut all: Vec<u8> = b.notes.iter().map(|n| pitch(score, 0, n.place)).collect();
        all.sort_unstable();
        all
    };
    beats(score).iter().map(sounds).collect()
}

/// The single notes of a tune.
fn notes(music: &str) -> Vec<u8> {
    pitches(&tune(music)).into_iter().flatten().collect()
}

fn lengths(music: &str) -> Vec<(i64, i64)> {
    let length = |b: &Beat| {
        let l = b.duration.length().unwrap();
        (l.numer(), l.denom())
    };
    beats(&tune(music)).iter().map(length).collect()
}

#[test]
fn letters_are_notes() {
    assert_eq!(notes("C D E F G A B c"), [60, 62, 64, 65, 67, 69, 71, 72]);
    assert_eq!(notes("C, c' ^C _B, =F"), [48, 84, 61, 58, 65]);
    assert_eq!(pitches(&tune("[CEG]4 z4")), [vec![60, 64, 67], vec![]]);
    // A sign holds until the bar ends, in every octave.
    assert_eq!(notes("^F F f | F"), [66, 66, 78, 65]);
}

#[test]
fn numbers_are_lengths() {
    assert_eq!(
        lengths("C C2 C3 C4 C/ C// C3/2 C/4"),
        [
            (1, 8),
            (1, 4),
            (3, 8),
            (1, 2),
            (1, 16),
            (1, 32),
            (3, 16),
            (1, 32)
        ]
    );
    // Dotted pairs, and a triplet.
    assert_eq!(
        lengths("C>D C<D (3CDE"),
        [
            (3, 16),
            (1, 16),
            (1, 16),
            (3, 16),
            (1, 12),
            (1, 12),
            (1, 12)
        ]
    );
    // A length no single note has is tied notes.
    let long = beats(&tune("C5 z3"));
    assert_eq!(long.len(), 3, "{long:#?}");
    assert!(long[1].notes[0].tie);
}

#[test]
fn a_tune_without_a_unit_takes_it_from_the_meter() {
    let value = |meter: &str| {
        let score = score(&format!("X:1\nT:\nM:{meter}\nK:C\nC |"));
        beats(&score)[0].duration.value
    };
    assert_eq!(value("6/8"), NoteValue::Eighth);
    assert_eq!(value("2/4"), NoteValue::Sixteenth);
}

#[test]
fn ties_and_rests() {
    let score = tune("C4- C4 | z4 x4 | Z | Z2 |");
    let all = beats(&score);
    assert!(all[1].notes[0].tie);
    assert_eq!(all[2].kind, BeatKind::Rest);
    assert_eq!(all[3].kind, BeatKind::Empty);
    assert_eq!(score.master_bars.len(), 5);
}

#[test]
fn bars_have_their_lines() {
    let score = tune("|: C8 | D8 |1 E8 :|2 F8 || G8 |]");
    let bars = &score.master_bars;
    assert_eq!(bars.len(), 5);
    assert!(bars[0].repeat_start);
    assert_eq!(bars[2].repeat_end, Some(2));
    let endings: Vec<u16> = bars.iter().map(|b| b.alternate_endings).collect();
    assert_eq!(endings, [0, 0, 1, 2, 0]);
    assert!(bars[3].double_bar);
    // Without a sign to go back to, a repeat goes back to the start or to the
    // last double bar.
    let score = tune("C8 || D8 | E8 :|");
    let starts: Vec<bool> = score.master_bars.iter().map(|b| b.repeat_start).collect();
    assert_eq!(starts, [false, true, false]);
    let score = tune("C8 | D8 :: E8 :|");
    let ends: Vec<_> = score.master_bars.iter().map(|b| b.repeat_end).collect();
    assert_eq!(ends, [None, Some(2), Some(2)]);
}

#[test]
fn an_upbeat_lasts_as_long_as_its_notes() {
    let score = tune("G2 | c8 | d6 |]");
    let free: Vec<bool> = score.master_bars.iter().map(|b| b.free_time).collect();
    assert_eq!(free, [true, false, true]);
    // Anywhere else a bar that is too short is a mistake to show.
    let score = tune("c8 | d6 | c8 |]");
    assert!(!score.master_bars[1].free_time);
}

#[test]
fn fields_change_what_comes_next() {
    let score = score(
        "X:1\nT:Test\nM:4/4\nL:1/8\nQ:1/4=100\n%%MIDI program 24\nK:D\nf8 | [M:3/4][K:F] B6 |\nQ:3/8=60\nM:C|\nf8 |",
    );
    let bars = &score.master_bars;
    assert_eq!(
        bars[1].time_signature,
        TimeSignature {
            numerator: 3,
            denominator: 4
        }
    );
    assert_eq!(bars[2].time_signature.denominator, 2);
    assert_eq!(pitches(&score), [vec![78], vec![70], vec![77]]);
    assert_eq!(score.initial_tempo, 100.0);
    // A tempo in dotted quarters is as fast in quarters.
    assert_eq!(bars[2].tempo_changes[0].bpm, 90.0);
    // One that nobody wrote is not for a page to show.
    let hides = |text: &str| read(text, 0).unwrap().hidden.tempo;
    assert!(hides("K:C\nC |") && !hides("Q:1/4=100\nK:C\nC |"));
}

#[test]
fn the_header_is_the_song_s() {
    let score = score(
        "X:7\nT:The Tune\nT:Another Name\nC:Me\nO:Here\nR:reel\nZ:You\nN:A note.\nM:4/4\nK:G\nG |",
    );
    let info = &score.info;
    assert_eq!(info.title, "The Tune");
    assert_eq!(info.subtitle, "Another Name");
    assert_eq!(info.music, "Me");
    let all = format!("{info:?}");
    for kept in ["Here", "reel", "You", "A note."] {
        assert!(all.contains(kept), "{kept} is not in {all}");
    }
}

#[test]
fn voices_are_tracks() {
    let score = score(
        "X:1\nT:Duet\nM:4/4\nL:1/4\n%%score 1 2\nV:1 name=\"Fiddle\" snm=\"F.\"\nV:2 name=\"Bass\" clef=bass\nK:C\nV:1\n%%MIDI program 40\nc4 | d4 |\nV:2\n%%MIDI program 33\nC,4 | G,,4 |",
    );
    let names: Vec<_> = score.tracks.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Fiddle", "Bass"]);
    assert_eq!(score.tracks[0].short_name, "F.");
    let programs = score.tracks.iter().map(|t| t.instrument.midi_program);
    assert_eq!(programs.collect::<Vec<_>>(), [40, 33]);
    assert_eq!(score.tracks[1].staves[0].bars[0].clef, Clef::Bass);
    // Voices in a round bracket share a staff, and so do those joined by &.
    let shared = "X:1\nT:\nM:4/4\nL:1/4\n%%score (1 2)\nK:C\nV:1\nc4 |\nV:2\nC4 & E4 |";
    let imported = read(shared, 0).unwrap().score;
    assert_eq!(imported.tracks.len(), 1);
    assert_eq!(imported.tracks[0].staves[0].bars[0].voices.len(), 3);
}

#[test]
fn strings_and_tunings() {
    let score = score(
        "X:1\nT:Tab\nM:4/4\nL:1/4\nV:1 clef=treble-8 capo=2\n%%strtab D,A,DGBe\nK:C\nV:1\n!3s!e [Ad] ^c !1s!g |",
    );
    let staff = &score.tracks[0].staves[0];
    let tuning: Vec<u8> = staff.tuning.iter().map(|p| p.0).collect();
    assert_eq!(tuning, [64, 59, 55, 50, 45, 38], "highest first");
    assert_eq!(staff.capo, 2);
    let place = |string, fret| NotePlace::Fretted { string, fret };
    let places: Vec<Vec<_>> = beats(&score)
        .iter()
        .map(|b| b.notes.iter().map(|n| n.place).collect())
        .collect();
    // The string that is named, or the one with the lowest fret.
    assert_eq!(places[0], [place(3, 7)]);
    assert_eq!(places[3], [place(1, 1)]);
}

/// A guitarist reads a tune an octave below a fiddler, in the first
/// positions.
#[test]
fn a_tune_for_any_instrument_is_a_guitar_s() {
    let read = |head: &str, music: &str| {
        let score = score(&format!("X:1\nT:\nM:4/4\nL:1/4\n{head}K:G\n{music}\n"));
        let track = &score.tracks[0];
        let staff = &track.staves[0];
        let (program, clef) = (track.instrument.midi_program, staff.bars[0].clef);
        (program, clef, staff.string_count(), pitches(&score)[0][0])
    };
    assert_eq!(read("", "G A B c |"), (25, Clef::Treble8vb, 6, 55));
    // Too low for that, but not for a guitar at the written pitch.
    assert_eq!(read("", "G, A, D C |"), (25, Clef::Treble8vb, 6, 43));
    assert_eq!(read("", "E, A, D C |"), (25, Clef::Treble8vb, 6, 40));
    assert_eq!(read("", "D, A, D C |"), (25, Clef::Treble, 6, 50));
    // Below a guitar, and out of reach of every string.
    assert_eq!(read("", "C,, A,, D, C, |").0, 33);
    assert_eq!(read("", "C,, c' d' e' |"), (0, Clef::Treble, 0, 36));
    // A song that says what plays it, or how it sounds, is as it says.
    assert_eq!(read("%%MIDI program 40\n", "G A B c |").3, 67);
    assert_eq!(read("%%MIDI program 24\n", "G A B c |").3, 67);
    assert_eq!(read("V:1 clef=treble+8\n", "G A B c |").3, 79);
    // The voices of a song stay as far apart as they are written.
    let duet = "X:1\nT:\nL:1/4\nM:4/4\nV:1\nV:2 clef=bass\nK:C\nV:1\nG A B c |\nV:2\nG, F, E, D, |";
    let duet = score(duet);
    let first = duet.tracks[0].staves[0].bars[0].voices[0].beats[0].notes[0].place;
    assert_eq!(pitch(&duet, 0, first), 67);
}

#[test]
fn marks_on_notes() {
    let score = tune(
        "!f!.C !>!D !trill!E TF !upbow!G !downbow!A !mordent!B !fermata!c | {g}c {/a}c !p!!<(!c c !<)!c !segno!c !fine!c z |",
    );
    let all = beats(&score);
    let effects = |at: usize| &all[at].notes[0].effects;
    assert!(effects(0).staccato);
    assert_eq!(all[0].notes[0].dynamic, Dynamic::F);
    assert_eq!(effects(1).accent, Some(Accent::Normal));
    assert!(effects(2).trill.is_some() && effects(3).trill.is_some());
    assert_eq!(all[4].effects.pick_stroke, Some(StrokeDirection::Up));
    assert_eq!(all[5].effects.pick_stroke, Some(StrokeDirection::Down));
    assert_eq!(effects(6).ornament, Some(Ornament::LowerMordent));
    let fermata = &score.master_bars[0].fermatas[0];
    assert_eq!(fermata.position, Ratio::new(7, 8).unwrap());
    let graces: Vec<_> = all.iter().filter_map(|b| b.grace).collect();
    assert_eq!(graces, [GraceKind::OnBeat, GraceKind::BeforeBeat]);
    assert!(all.iter().any(|b| b.hairpin == Some(Hairpin::Crescendo)));
    let signs = &score.master_bars[1].directions;
    assert_eq!(signs, &[Direction::Segno, Direction::Fine]);
}

#[test]
fn chords_words_and_texts() {
    let score = tune("\"Am\"A2 \"^softly\"c2 \"C/G\"[ce]4 |\nw:Sing to me");
    let track = &score.tracks[0];
    let all = beats(&score);
    let name = |at: usize| track.chords[all[at].chord.unwrap()].name.as_str();
    assert_eq!((name(0), name(2)), ("Am", "C/G"));
    assert_eq!(all[1].text, "softly");
    assert_eq!(track.lyrics[0].text, "Sing to me");
}

#[test]
fn sections_have_names() {
    let score = tune("P:A\nC8 |\nP:B. Chorus\nD8 |\nT:The End\nE8 |");
    let marker = |at: usize| score.master_bars[at].marker.clone().unwrap();
    assert_eq!(marker(0).letter, "A");
    assert_eq!(
        (marker(1).letter, marker(1).text),
        ("B".into(), "Chorus".into())
    );
    assert_eq!(marker(2).text, "The End");
}

#[test]
fn drums_are_keys_of_the_kit() {
    let score = score(
        "X:1\nT:\nM:4/4\nL:1/4\nV:1 clef=perc\nK:C\nV:1\n%%MIDI channel 10\n[C,,^C,] ^F,, D,, ^F,, |",
    );
    let track = &score.tracks[0];
    assert!(track.instrument.percussion);
    let first = &track.staves[0].bars[0].voices[0].beats[0];
    let keys: Vec<_> = first.notes.iter().map(|n| n.place).collect();
    assert_eq!(
        keys,
        [NotePlace::Pitched(Pitch(49)), NotePlace::Pitched(Pitch(36))]
    );
}

#[test]
fn a_songbook_is_read_a_song_at_a_time() {
    let book = include_str!("../fixtures/songbook.abc");
    let names: Vec<String> = songs(book).iter().map(Listed::to_string).collect();
    assert_eq!(
        names,
        [
            "1. The Rusty Crab",
            "2. Walking the Lifetimes",
            "3. Borrow Checker's Lullaby",
            "4. Notes Without a Home"
        ]
    );
    let titles = (0..4).map(|i| read(book, i).unwrap().score.info.title);
    assert!(titles.eq(songs(book).into_iter().map(|s| s.title)));
    // What the file's header says holds for every song.
    let third = read(book, 2).unwrap().score;
    assert!(third.info.music.contains("The OxiGuitar contributors"));
    assert!(read(book, 4).is_err());
}

#[test]
fn what_oxiguitar_lacks_is_named() {
    let log = |music: &str| {
        let imported = read(&format!("X:1\nT:\nM:4/4\nL:1/8\nK:C\n{music}\n"), 0).unwrap();
        assert_ne!(imported.log, [], "{music}");
        imported.log[0].clone()
    };
    let roll = log("~G4 z4 |");
    assert!(roll.lost && roll.message.contains("roll"), "{roll:?}");
    assert_eq!(roll.place, "line 6");
    assert_eq!(log("~G4 z4 | ~A4 ~A4 |").count, 3);
    assert!(log("!wibble!G8 |").message.contains("wibble"));
}

#[test]
fn a_song_that_asks_for_too_much_is_cut() {
    let read = |music: &str| read(&format!("X:1\nK:C\n{music}\n"), 0).unwrap();
    let long = read("C | Z4000 | Z4000 | D |");
    assert!(long.score.master_bars.len() < 6_000);
    assert!(long.log.iter().any(|e| e.message.contains("too long")));
    // Absurd lengths are no notes, and don't stop the rest.
    let odd = read("C99999999999999999999 D/99999999999999999999 E | Z4000000000 |");
    assert!(pitches(&odd.score).contains(&vec![52]));
}
