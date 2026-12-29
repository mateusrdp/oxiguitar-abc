// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Damaged texts: the fixtures cut short at every length and with
//! characters changed thousands of times read as a score or an error, never
//! a panic (FMT-1); what reads also writes, and settles. The fuzz target
//! (`fuzz/`) does the same for as long as it is let run, on nightly Rust.

use std::panic::catch_unwind;

use oxiguitar_abc::Part;
use oxiguitar_abc_plugin::{chooser::Answer, read_score, write_score};

const ROUNDS: usize = 1500;

const FIXTURES: [&str; 2] = [
    include_str!("../fixtures/songbook.abc"),
    include_str!("../fixtures/two-guitars.abc"),
];

/// Reads every song of `data`; a score that reads must hold together, and
/// write as a text that reads. Says what went wrong.
fn survives(data: &[u8]) -> Result<(), String> {
    let result = catch_unwind(|| {
        let text = String::from_utf8_lossy(data);
        let songs = oxiguitar_abc::songs(&text).len();
        for song in 0..songs.max(1) {
            let Ok((score, _)) = read_score(data, |_| Answer::Song(song)) else {
                continue;
            };
            let (written, _) = write_score(&score);
            read_score(&written, |_| Answer::None)
                .map_err(|e| format!("written, it doesn't read back: {}", e.message))?;
            let last = score.master_bars.len().saturating_sub(1);
            let beats = Part::Beats {
                track: 0,
                staff: 0,
                voice: 0,
                from: (0, 1),
                to: (last, 1),
            };
            oxiguitar_abc::read(&oxiguitar_abc::copy(&score, &beats).text, 0)
                .map_err(|e| format!("copied, it doesn't read back: {e}"))?;
        }
        Ok(())
    });
    result.unwrap_or_else(|_| Err("panicked".to_owned()))
}

#[test]
fn texts_cut_short_never_panic() {
    for text in FIXTURES {
        for len in 0..text.len() {
            assert_eq!(
                survives(&text.as_bytes()[..len]),
                Ok(()),
                "cut to {len} bytes"
            );
        }
    }
}

#[test]
fn texts_with_characters_changed_never_panic() {
    // A small xorshift: the same changes on every run.
    let mut state: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    for text in FIXTURES {
        for round in 0..ROUNDS {
            let mut changed = text.as_bytes().to_vec();
            for _ in 0..1 + next(4) {
                let (at, from) = (next(changed.len()), next(changed.len()));
                match next(5) {
                    0 => changed[at] = next(256) as u8,
                    1 => changed[at] = b"(){}[]|:!\"&9/^-"[next(15)],
                    2 => {
                        changed.remove(at);
                    }
                    3 => changed.splice(at..at, *b"99999999").for_each(drop),
                    _ => {
                        let piece = changed[from..(from + 20).min(changed.len())].to_vec();
                        changed.splice(at..at, piece).for_each(drop);
                    }
                }
            }
            assert_eq!(
                survives(&changed),
                Ok(()),
                "round {round}: {}",
                String::from_utf8_lossy(&changed)
            );
        }
    }
}

/// Older files are Latin-1.
#[test]
fn latin_1_texts_keep_their_letters() {
    let (score, log) = read_score(b"X:1\nT:Caf\xe9\nK:C\nC|\n", |_| Answer::NotAsked).unwrap();
    assert_eq!((score.info.title.as_str(), log.len()), ("Caf\u{e9}", 0));
}
