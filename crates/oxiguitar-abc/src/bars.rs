// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! What reading and writing have to agree on about bars.

use oxiguitar_model::{BeatKind, Ratio, Score, TimeSignature, Voice};

use crate::length::ratio;

/// The length of the longest voice in bar `bar`, in any track.
pub(crate) fn length(score: &Score, bar: usize) -> Ratio {
    let staves = score.tracks.iter().flat_map(|t| &t.staves);
    let voices = staves
        .filter_map(|s| s.bars.get(bar))
        .flat_map(|b| &b.voices);
    let lengths = voices.filter(|v| !v.is_empty()).filter_map(Voice::length);
    lengths.max().unwrap_or(Ratio::ZERO)
}

/// Whether bar `bar` is a part of a bar: shorter than its time signature,
/// where a song starts or ends, or at a repeat, an ending, a section or a
/// double bar line. A pickup is one, and so are the two halves of a bar that
/// a repeat sign parts. ABC has them everywhere, and they last as long as
/// their notes do; a bar that is short anywhere else is a mistake to see.
pub(crate) fn is_part(score: &Score, bar: usize) -> bool {
    let bars = &score.master_bars;
    let Some(here) = bars.get(bar) else {
        return false;
    };
    let parted = |left: usize| {
        let (Some(a), Some(b)) = (bars.get(left), bars.get(left + 1)) else {
            return true;
        };
        a.repeat_end.is_some()
            || a.double_bar
            || b.repeat_start
            || b.marker.is_some()
            || a.alternate_endings != b.alternate_endings
    };
    let length = length(score, bar);
    length > Ratio::ZERO
        && here.expected_length().is_some_and(|full| length < full)
        && (bar == 0 || parted(bar - 1) || parted(bar))
}

/// The length that notes are beamed over: a quarter, or three eighths where
/// beats go in threes. The engraver's own, so that a beam that is as it would
/// be drawn anyway needs no word.
fn beam_unit(time: TimeSignature) -> Ratio {
    let compound = time.numerator.is_multiple_of(3) && time.numerator > 3;
    match time.denominator {
        16 => ratio(1, 8),
        8 if compound || time.numerator == 3 => ratio(3, 8),
        _ => ratio(1, 4),
    }
}

/// Whether notes that start at `a` and `b` in a bar share a beam when nobody
/// says so.
pub(crate) fn share_beam(time: TimeSignature, a: Ratio, b: Ratio) -> bool {
    let unit = |at: Ratio| {
        let units = at.checked_div(beam_unit(time)).unwrap_or(Ratio::ZERO);
        units.numer().div_euclid(units.denom())
    };
    unit(a) == unit(b)
}

/// Whether every beat of a voice is a placeholder: there is nothing to see or
/// hear.
pub(crate) fn is_silent(voice: &Voice) -> bool {
    voice.beats.iter().all(|b| b.kind == BeatKind::Empty)
}
