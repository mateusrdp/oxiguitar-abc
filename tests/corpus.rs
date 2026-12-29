// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The test corpus (`tests/support/corpus.rs`: `OXIGUITAR_CORPUS`, or
//! `corpus/files/`; never committed): every ABC file in it, recognised by its
//! first characters, reads into a score that holds together and crosses the
//! plugin interface unchanged, every song of a songbook (up to 200); written
//! back it settles, and any of its bars or beats copied alone read too. Any
//! other file is left alone. `cargo test --test corpus -- --nocapture`; with
//! no corpus it checks nothing (unless `OXIGUITAR_CORPUS_REQUIRED` is set).

#[path = "support/corpus.rs"]
mod corpus;

use std::path::Path;

use corpus::Outcome;
use oxiguitar_abc::{Listed, Part};
use oxiguitar_abc_plugin::{chooser::Answer, read_score, write_score};
use oxiguitar_model::{Score, wire};
use oxiguitar_plugin::api::manifest::Manifest;
use oxiguitar_plugin::api::signature::Sniff;

fn is_abc(data: &[u8]) -> bool {
    let manifest: Manifest = serde_json::from_str(include_str!("../manifest.json")).unwrap();
    let sniff = Sniff::new(data);
    manifest.formats[0]
        .signatures
        .iter()
        .any(|s| s.matches(&sniff))
}

/// The most songs of one songbook that are looked at: some hold thousands.
const MOST_SONGS: usize = 200;

fn reads(data: &[u8]) -> Result<Outcome, String> {
    if !is_abc(data) {
        return Ok(Outcome::NotTaken);
    }
    let mut songs = 1;
    let count = |listed: &[Listed]| {
        songs = listed.len();
        Answer::Song(0)
    };
    read_score(data, count).map_err(|e| e.message)?;
    for song in 0..songs.min(MOST_SONGS) {
        check(data, song).map_err(|e| format!("song {}: {e}", song + 1))?;
    }
    Ok(Outcome::Passed)
}

fn check(data: &[u8], song: usize) -> Result<(), String> {
    let (score, _) = read_score(data, |_| Answer::Song(song)).map_err(|e| e.message)?;
    if wire::from_wire(wire::to_wire(&score))? != score {
        return Err("the score changes crossing the plugin interface".into());
    }
    let trip = |s: &Score| {
        let (score, _) = read_score(&write_score(s).0, |_| Answer::None)
            .map_err(|e| format!("written, it doesn't read back: {}", e.message))?;
        Ok::<_, String>(score)
    };
    let first = trip(&score)?;
    if trip(&first)? != first {
        return Err("written twice, it doesn't settle".into());
    }
    let last = score.master_bars.len().saturating_sub(1);
    for bar in [0, last / 2, last] {
        let bars = Part::Bars {
            tracks: 0..=usize::MAX,
            bars: bar..=last.min(bar + 3),
        };
        let beats = Part::Beats {
            track: 0,
            staff: 0,
            voice: 0,
            from: (bar, 1),
            to: (last.min(bar + 1), 2),
        };
        for part in [bars, beats] {
            let text = oxiguitar_abc::copy(&score, &part).text;
            let copied = oxiguitar_abc::read(&text, 0)
                .map_err(|e| format!("copied from bar {}: {e}", bar + 1))?;
            if !copied.log.is_empty() {
                return Err(format!("copied from bar {}: {:?}", bar + 1, copied.log));
            }
        }
    }
    Ok(())
}

#[test]
fn every_corpus_abc_file_reads() {
    let fallback = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus/files");
    corpus::check("abc read", &fallback, |_, data| reads(data));
}

/// The picking itself: what it takes and what it leaves.
#[test]
fn abc_files_are_recognised_by_their_contents() {
    for own in [
        &include_bytes!("../fixtures/songbook.abc")[..],
        include_bytes!("../fixtures/two-guitars.abc"),
    ] {
        assert!(matches!(reads(own), Ok(Outcome::Passed)));
    }
    assert!(!is_abc(b"\x18FICHIER GUITAR PRO v3.00"));
    assert!(!is_abc(b""));
}
