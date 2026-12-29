// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Some bars or beats of a song as a song of their own, to be written into a
//! note or sent to someone: what held where they start holds from their first
//! beat.

use std::ops::RangeInclusive;

use oxiguitar_model::{
    Bar, Beat, LyricLine, MasterBar, NotePlace, Ratio, Score, Staff, TempoChange, Track, Voice,
};

use crate::lyrics;

/// What is copied of a song. Everything is counted from 0, and what lies past
/// the song's end is left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// Whole bars of some tracks.
    Bars {
        /// The tracks.
        tracks: RangeInclusive<usize>,
        /// The bars.
        bars: RangeInclusive<usize>,
    },
    /// Beats of one voice.
    Beats {
        /// The track.
        track: usize,
        /// The staff of the track.
        staff: usize,
        /// The voice of the staff.
        voice: usize,
        /// The first one: its bar, and which beat of the bar it is.
        from: (usize, usize),
        /// The last one.
        to: (usize, usize),
    },
}

impl Part {
    fn starts_song(&self) -> bool {
        match self {
            Part::Bars { bars, .. } => *bars.start() == 0,
            Part::Beats { from, .. } => *from == (0, 0),
        }
    }
}

/// A part of `score`. The header stays behind: a title belongs to the whole
/// song.
pub fn excerpt(score: &Score, part: &Part) -> Score {
    take(score, part).0
}

/// A part of `score`, and whether the song shows a tempo where it starts: it
/// does at its own start, and where the tempo changes.
pub(crate) fn take(score: &Score, part: &Part) -> (Score, bool) {
    let (tracks, bars) = match part {
        Part::Bars { tracks, bars } => (tracks.clone(), bars.clone()),
        Part::Beats {
            track, from, to, ..
        } => (*track..=*track, from.0..=to.0),
    };
    let mut out = Score {
        initial_tempo: tempo_at(score, *bars.start(), Ratio::ZERO),
        tempo_label: if part.starts_song() {
            score.tempo_label.clone()
        } else {
            String::new()
        },
        master_bars: slice(&score.master_bars, &bars).to_vec(),
        ..Score::default()
    };
    for track in slice(&score.tracks, &tracks) {
        out.tracks.push(cut(track, &bars, part));
    }
    if let Part::Beats { from, to, .. } = part {
        let whole = score.tracks.get(*tracks.start()).and_then(|t| {
            let Part::Beats { staff, voice, .. } = part else {
                return None;
            };
            Some((t.staves.get(*staff)?, *voice))
        });
        if let Some((staff, voice)) = whole {
            trim_masters(&mut out.master_bars, staff, voice, *from, *to);
            let start = time_of(staff, voice, *from);
            out.initial_tempo = tempo_at(score, from.0, start);
        }
    }
    let mut shows_tempo = part.starts_song();
    // A change where the part starts is the tempo it starts in.
    if let Some(first) = out.master_bars.first_mut() {
        let at_start = |c: &TempoChange| c.position == Ratio::ZERO && !c.linear;
        if let Some(change) = first.tempo_changes.iter().rfind(|c| at_start(c)) {
            out.initial_tempo = change.bpm;
            out.tempo_label = change.label.clone();
            shows_tempo = true;
        }
        first.tempo_changes.retain(|c| !at_start(c));
    }
    (out, shows_tempo)
}

/// The part of `all` in `range` that is there.
fn slice<'a, T>(all: &'a [T], range: &RangeInclusive<usize>) -> &'a [T] {
    let end = range.end().saturating_add(1).min(all.len());
    all.get(*range.start()..end).unwrap_or_default()
}

/// The tempo at a place, before what changes there.
fn tempo_at(score: &Score, bar: usize, position: Ratio) -> f64 {
    let bars = score.master_bars.iter().enumerate();
    let mut before = bars
        .take(bar.saturating_add(1))
        .flat_map(|(i, m)| m.tempo_changes.iter().map(move |c| (i, c)));
    let last = before.rfind(|(i, c)| (*i, c.position) < (bar, position));
    last.map_or(score.initial_tempo, |(_, c)| c.bpm)
}

/// How far into its bar a beat starts.
fn time_of(staff: &Staff, voice: usize, (bar, beat): (usize, usize)) -> Ratio {
    let voice = staff.bars.get(bar).and_then(|b| b.voices.get(voice));
    let before = voice.map_or(&[][..], |v| &v.beats[..beat.min(v.beats.len())]);
    let lengths = before.iter().filter(|b| b.grace.is_none());
    lengths
        .filter_map(|b| b.duration.length())
        .try_fold(Ratio::ZERO, Ratio::checked_add)
        .unwrap_or(Ratio::ZERO)
}

/// Keeps what happens in the bars while the copied beats last.
fn trim_masters(
    masters: &mut [MasterBar],
    staff: &Staff,
    voice: usize,
    from: (usize, usize),
    to: (usize, usize),
) {
    let start = time_of(staff, voice, from);
    let end = time_of(staff, voice, (to.0, to.1.saturating_add(1)));
    let beats = |bar: usize| {
        let voice = staff.bars.get(bar).and_then(|b| b.voices.get(voice));
        voice.map_or(0, |v| v.beats.len())
    };
    if to.1.saturating_add(1) < beats(to.0)
        && let Some(last) = masters.last_mut()
    {
        last.repeat_end = None;
        last.double_bar = false;
        last.tempo_changes.retain(|c| c.position < end);
        last.fermatas.retain(|f| f.position < end);
        last.directions.retain(|d| d.is_sign());
    }
    if from.1 > 0
        && let Some(first) = masters.first_mut()
    {
        first.repeat_start = false;
        first.marker = None;
        first.directions.retain(|d| !d.is_sign());
        first.tempo_changes.retain(|c| c.position >= start);
        first.fermatas.retain(|f| f.position >= start);
        let earlier = |at: Ratio| at.checked_sub(start).unwrap_or(Ratio::ZERO);
        for change in &mut first.tempo_changes {
            change.position = earlier(change.position);
        }
        for fermata in &mut first.fermatas {
            fermata.position = earlier(fermata.position);
        }
    }
}

/// The part of a track.
fn cut(track: &Track, bars: &RangeInclusive<usize>, part: &Part) -> Track {
    let staves = track.staves.iter().enumerate();
    let kept = staves.filter(|(i, _)| match part {
        Part::Bars { .. } => true,
        Part::Beats { staff, .. } => i == staff,
    });
    let mut out = Track {
        name: track.name.clone(),
        short_name: track.short_name.clone(),
        color: track.color,
        instrument: track.instrument,
        mix: track.mix,
        chords: track.chords.clone(),
        staves: kept
            .map(|(_, s)| Staff {
                tuning: s.tuning.clone(),
                bars: slice(&s.bars, bars).to_vec(),
                ..*s
            })
            .collect(),
        ..Track::default()
    };
    for staff in &mut out.staves {
        for bar in &mut staff.bars {
            // Its music is in the bar, sign or not.
            bar.simile = None;
        }
        if let Part::Beats {
            voice, from, to, ..
        } = part
        {
            keep_beats(&mut staff.bars, *voice, from.1, to.1);
        }
        strike_first_notes(&mut staff.bars);
    }
    out.lyrics = words(track, bars, part);
    out
}

/// Keeps one voice, from beat `from` of the first bar to beat `to` of the
/// last.
fn keep_beats(bars: &mut [Bar], voice: usize, from: usize, to: usize) {
    let last = bars.len().saturating_sub(1);
    for (i, bar) in bars.iter_mut().enumerate() {
        let mut beats: Vec<Beat> = match bar.voices.get_mut(voice) {
            Some(v) => std::mem::take(&mut v.beats),
            None => Vec::new(),
        };
        if i == last {
            beats.truncate(to.saturating_add(1));
        }
        if i == 0 {
            beats.drain(..from.min(beats.len()));
        }
        bar.voices = vec![Voice { beats }];
    }
}

/// The words on what is copied.
fn words(track: &Track, bars: &RangeInclusive<usize>, part: &Part) -> Vec<LyricLine> {
    // Lyrics are sung by the first voice of the first staff.
    let sung = match part {
        Part::Bars { .. } => true,
        Part::Beats { staff, voice, .. } => (*staff, *voice) == (0, 0),
    };
    let Some(staff) = track.staves.first().filter(|_| sung) else {
        return Vec::new();
    };
    let inside = |place: (usize, usize)| match part {
        Part::Bars { .. } => bars.contains(&place.0),
        Part::Beats { from, to, .. } => (*from..=*to).contains(&place),
    };
    let lines = track.lyrics.iter().filter_map(|line| {
        let mut kept = lyrics::places(line, staff);
        kept.retain(|(place, _)| inside(*place));
        let first = kept.iter().position(|(_, s)| !s.text.is_empty())?;
        let start = kept[first].0.0;
        let from = kept.iter().position(|(place, _)| place.0 == start)?;
        // What came before in the bar was sung there too.
        let text: Vec<_> = kept.drain(from..).map(|(_, s)| s).collect();
        Some(LyricLine {
            start_bar: start - bars.start(),
            text: lyrics::as_text(&text),
        })
    });
    lines.collect()
}

/// A note tied to one that stayed behind is struck.
fn strike_first_notes(bars: &mut [Bar]) {
    for voice in 0..bars.iter().map(|b| b.voices.len()).max().unwrap_or(0) {
        let mut sounded: Vec<NotePlace> = Vec::new();
        let same = |a: &NotePlace, b: &NotePlace| match (a, b) {
            (NotePlace::Fretted { string: a, .. }, NotePlace::Fretted { string: b, .. }) => a == b,
            _ => a == b,
        };
        let beats = bars
            .iter_mut()
            .filter_map(|b| b.voices.get_mut(voice))
            .flat_map(|v| &mut v.beats);
        for note in beats.flat_map(|b| &mut b.notes) {
            if !sounded.iter().any(|p| same(p, &note.place)) {
                note.tie = false;
                sounded.push(note.place);
            }
        }
    }
}
