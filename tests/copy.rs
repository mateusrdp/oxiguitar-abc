// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! "Copy as ABC": what a selection means, and that the bars or beats stand on
//! their own.

use std::sync::{Arc, Mutex};

use oxiguitar_abc::{Hidden, Imported, Part, copy, excerpt, read, write};
use oxiguitar_abc_plugin::{Abc, COPY, copied, part};
use oxiguitar_model::{Beat, NotePlace, Ratio, Score, wire};
use oxiguitar_plugin::api::message::{HostAnswer, HostRequest};
use oxiguitar_plugin::{Error, Host, HostServices, Plugin, Position, Selection};

const SONG: &str = include_str!("../fixtures/two-guitars.abc");

fn song() -> Score {
    read(SONG, 0).unwrap().score
}

fn bars(tracks: (usize, usize), bars: (usize, usize)) -> Part {
    Part::Bars {
        tracks: tracks.0..=tracks.1,
        bars: bars.0..=bars.1,
    }
}

fn beats(from: (usize, usize), to: (usize, usize)) -> Part {
    Part::Beats {
        track: 0,
        staff: 0,
        voice: 0,
        from,
        to,
    }
}

/// The copy, read again.
fn back(score: &Score, part: &Part) -> Imported {
    let written = copy(score, part);
    let imported = read(&written.text, 0).unwrap();
    assert_eq!(imported.log, [], "{}", written.text);
    imported
}

/// The notes and lengths of the first voice, bar by bar.
fn first_voice(score: &Score, track: usize) -> Vec<Vec<(Ratio, Vec<NotePlace>)>> {
    let beat = |b: &Beat| {
        let places = b.notes.iter().map(|n| n.place).collect();
        (b.duration.length().unwrap(), places)
    };
    let bars = score.tracks[track].staves[0].bars.iter();
    bars.map(|b| b.voices[0].beats.iter().map(beat).collect())
        .collect()
}

#[test]
fn a_selection_is_bars_or_beats() {
    let caret = Selection::Caret {
        track: 1,
        staff: 0,
        voice: 0,
        bar: 3,
        beat: 2,
        string: 0,
    };
    assert_eq!(part(&caret), bars((1, 1), (3, 3)));
    let whole = Selection::Bars {
        first_track: 0,
        last_track: 2,
        first_bar: 2,
        last_bar: 4,
    };
    assert_eq!(part(&whole), bars((0, 2), (2, 4)));
    // From either end.
    let (a, b) = (Position { bar: 1, beat: 3 }, Position { bar: 2, beat: 0 });
    for (from, to) in [(a, b), (b, a)] {
        let selected = Selection::Beats {
            track: 0,
            staff: 0,
            voice: 0,
            from,
            to,
        };
        assert_eq!(part(&selected), beats((1, 3), (2, 0)));
    }
}

#[test]
fn copied_bars_read_back_alone() {
    let song = song();
    let copied = back(&song, &bars((0, 1), (4, 5))).score;
    assert_eq!((copied.tracks.len(), copied.master_bars.len()), (2, 2));
    // What held there holds from the first bar: its tempo, time and key.
    assert_eq!(copied.initial_tempo, 96.0);
    for (a, b) in copied.master_bars.iter().zip(&song.master_bars[4..]) {
        assert_eq!(a.time_signature, b.time_signature);
        assert_eq!(a.key_signature, b.key_signature);
    }
    let staff = &copied.tracks[0].staves[0];
    assert_eq!(staff.tuning, song.tracks[0].staves[0].tuning);
    assert_eq!(staff.capo, 2);
    assert_eq!(copied.tracks[1].name, "Bass");
    for track in 0..2 {
        assert_eq!(first_voice(&copied, track), first_voice(&song, track)[4..6]);
    }
    assert_eq!(copied.info.title, "", "a title belongs to the whole song");
}

/// A part of a bar is a part of a bar: nothing is filled up with rests, and
/// nothing beside it comes along.
#[test]
fn copied_beats_are_those_beats() {
    let song = song();
    let whole = first_voice(&song, 0);
    let copied = back(&song, &beats((0, 1), (0, 2)));
    assert_eq!(first_voice(&copied.score, 0), [whole[0][1..=2].to_vec()]);
    // Bars of any length, so the copy isn't one that is too short.
    assert!(copied.score.master_bars[0].free_time);
    // Over a bar line, from a voice of one track only.
    let copied = back(&song, &beats((0, 4), (1, 1))).score;
    assert_eq!(
        first_voice(&copied, 0),
        [whole[0][4..].to_vec(), whole[1][..=1].to_vec()]
    );
    assert_eq!(copied.tracks.len(), 1);
    let one = back(&song, &beats((3, 0), (3, 0))).score;
    assert_eq!(first_voice(&one, 0), [whole[3][..1].to_vec()]);
}

/// Drawn, it is the bars and nothing else: what they need but don't show in
/// the song is in the text, and hidden.
#[test]
fn a_copy_hides_what_its_bars_do_not_show() {
    let song = song();
    let written = copy(&song, &bars((1, 1), (1, 2)));
    assert_eq!(
        written.text.replace(env!("CARGO_PKG_VERSION"), "VERSION"),
        r#"X:1
T:
I:abc-creator OxiGuitar ABC VERSION
%%printtempo 0
%%barnumbers -1
M:4/4
L:1/8
Q:1/4=132
V:1 name="Bass" snm="Bs." clef=bass-8
%%strtab E,,A,,D,G,
K:G
V:1
%%MIDI program 33
G,,8 | [1 D,4 z4 :|
"#
    );
    let all = Hidden {
        tempo: true,
        bar_numbers: true,
    };
    let imported = read(&written.text, 0).unwrap();
    assert_eq!(imported.hidden, all);
    assert_eq!(imported.score.initial_tempo, 132.0, "hidden, but there");
    // A song shows its tempo where it starts and where it changes.
    let tempo = |part: Part| back(&song, &part).hidden.tempo;
    let shown = [0, 1, 4, 5].map(|bar| tempo(bars((0, 0), (bar, bar))));
    assert_eq!(shown, [false, true, false, true]);
    assert!(tempo(beats((0, 1), (0, 2))));
    // And a whole song that is saved hides nothing.
    let saved = write(&song).text;
    assert_eq!(read(&saved, 0).unwrap().hidden, Hidden::default());
}

/// By its signature, another program (the Obsidian plugin) knows a copy.
#[test]
fn a_copy_is_signed() {
    let text = copy(&song(), &bars((0, 0), (0, 0))).text;
    assert!(text.contains(&format!("\nI:abc-creator {}\n", oxiguitar_abc::CREATOR)));
    assert!(oxiguitar_abc::CREATOR.starts_with("OxiGuitar "));
}

/// Nothing in it can end the code block it is pasted into, or the song.
#[test]
fn a_copy_stays_in_its_code_block() {
    let mut song = song();
    song.tracks[0].name = "```\n\n~~~".to_owned();
    let beat = &mut song.tracks[0].staves[0].bars[0].voices[0].beats[0];
    beat.text = "```\n\n```".to_owned();
    song.master_bars[0].marker.as_mut().unwrap().text = "\n```\nX:2".to_owned();
    song.tracks[0].lyrics[0].text = "``` ~~~ one".to_owned();
    let text = copy(&song, &bars((0, 0), (0, 0))).text;
    for line in text.lines() {
        assert_ne!(line, "", "{text}");
        assert!(!line.trim_start().starts_with("```"), "{text}");
        assert!(!line.trim_start().starts_with("~~~"), "{text}");
    }
    assert_eq!(oxiguitar_abc::songs(&text).len(), 1);
}

#[test]
fn a_tie_to_a_note_left_behind_is_struck() {
    let song = read("X:1\nM:4/4\nL:1/4\nK:C\nc4- | c2- c2 |", 0)
        .unwrap()
        .score;
    for (part, ties) in [
        (bars((0, 0), (1, 1)), vec![false, true]),
        (beats((1, 1), (1, 1)), vec![false]),
    ] {
        let part = excerpt(&song, &part);
        let beats = &part.tracks[0].staves[0].bars[0].voices[0].beats;
        let found: Vec<_> = beats.iter().map(|b| b.notes[0].tie).collect();
        assert_eq!(found, ties);
    }
}

#[test]
fn only_the_words_and_chords_of_those_beats() {
    let text =
        "X:1\nM:4/4\nL:1/4\nK:C\n\"C\"c \"F\"d \"G\"e f | \"Am\"g4 |\nw:one two three four five";
    let song = read(text, 0).unwrap().score;
    let part = excerpt(&song, &beats((0, 1), (0, 2)));
    let track = &part.tracks[0];
    assert_eq!(track.lyrics[0].text, "two three");
    let text = copy(&song, &beats((0, 1), (0, 2))).text;
    assert!(text.contains("\"F\"d \"G\"e |]"), "{text}");
    assert_eq!(text.matches('"').count(), 4, "{text}");
}

#[test]
fn what_is_past_the_end_is_left_out() {
    let song = song();
    let part = excerpt(&song, &bars((1, 99), (4, usize::MAX)));
    assert_eq!((part.tracks.len(), part.master_bars.len()), (2, 3));
    for part in [
        bars((1, 99), (4, usize::MAX)),
        bars((50, 60), (70, 80)),
        beats((3, 90), (90, 3)),
        beats((90, 0), (91, 0)),
    ] {
        excerpt(&song, &part).check_structure().unwrap();
        read(&copy(&song, &part).text, 0).unwrap();
    }
}

#[test]
fn the_footer_says_what_was_copied() {
    for (part, said) in [
        (bars((0, 0), (2, 2)), "Copied bar 3."),
        (bars((0, 0), (2, 4)), "Copied bars 3 to 5."),
        (beats((1, 0), (1, 0)), "Copied beat 1 of bar 2."),
        (beats((1, 0), (1, 2)), "Copied beats 1 to 3 of bar 2."),
        (
            beats((1, 3), (2, 0)),
            "Copied beat 4 of bar 2 to beat 1 of bar 3.",
        ),
    ] {
        assert_eq!(copied(&part, &[]), said);
    }
    let lost = oxiguitar_abc::Entry {
        lost: true,
        message: "bends are left out".to_owned(),
        place: String::new(),
        count: 1,
    };
    assert_eq!(
        copied(&bars((0, 0), (2, 2)), &[lost]),
        "Copied bar 3. Not everything fits: bends are left out."
    );
}

/// OxiGuitar with a song open and some of it selected.
struct Desk {
    song: Option<(Score, Selection)>,
    clipboard: Mutex<String>,
}

impl HostServices for Desk {
    fn request(&self, request: HostRequest<'_>) -> Result<HostAnswer<'static>, Error> {
        Ok(match request {
            HostRequest::Selection => {
                HostAnswer::Selection(self.song.as_ref().map(|(_, selected)| *selected))
            }
            HostRequest::Score => HostAnswer::Score {
                revision: 1,
                score: self
                    .song
                    .as_ref()
                    .map(|(song, _)| Box::new(wire::to_wire(song))),
            },
            HostRequest::Copy { text } => {
                *self.clipboard.lock().unwrap() = text;
                HostAnswer::Done
            }
            other => panic!("the plugin asked for {other:?}"),
        })
    }
}

#[test]
fn the_tool_puts_the_text_on_the_clipboard() {
    let run = |song| {
        let desk = Arc::new(Desk {
            song,
            clipboard: Mutex::default(),
        });
        let plugin = Abc::start(Host::new(desk.clone())).unwrap();
        let said = plugin.tool(COPY).unwrap().run(None).unwrap();
        (said, desk.clipboard.lock().unwrap().clone())
    };
    let selected = Selection::Beats {
        track: 0,
        staff: 0,
        voice: 0,
        from: Position { bar: 0, beat: 1 },
        to: Position { bar: 0, beat: 2 },
    };
    let (said, text) = run(Some((song(), selected)));
    assert_eq!(said, "Copied beats 2 to 3 of bar 1.");
    assert_eq!(text, copy(&song(), &beats((0, 1), (0, 2))).text);
    let (said, text) = run(None);
    assert!(said.starts_with("Open a score first") && text.is_empty());
}
