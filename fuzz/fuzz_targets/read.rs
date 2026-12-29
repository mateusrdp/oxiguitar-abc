// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Any bytes, read as ABC: an error or a score that holds together, never a
//! panic, a hang or an allocation of what the text claims; and a score that
//! reads writes as a text that reads, whole and in part.

#![no_main]

use libfuzzer_sys::fuzz_target;
use oxiguitar_abc::Part;
use oxiguitar_abc_plugin::{chooser::Answer, read_score, write_score};

fuzz_target!(|data: &[u8]| {
    // The last song, so that the ones before it are looked at too.
    let last = |songs: &[oxiguitar_abc::Listed]| Answer::Song(songs.len() - 1);
    if let Ok((score, _)) = read_score(data, last) {
        let (written, _) = write_score(&score);
        assert!(read_score(&written, last).is_ok());
        let bars = Part::Bars {
            tracks: 0..=0,
            bars: 1..=2,
        };
        let beats = Part::Beats {
            track: 0,
            staff: 0,
            voice: 0,
            from: (0, 1),
            to: (1, 0),
        };
        for part in [bars, beats] {
            assert!(oxiguitar_abc::read(&oxiguitar_abc::copy(&score, &part).text, 0).is_ok());
        }
    }
});
