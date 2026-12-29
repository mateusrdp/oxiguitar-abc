// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! ABC notation, the text format folk tunes are shared in: [`songs()`] lists
//! what a text holds, [`read()`] makes OxiGuitar's score of one of its songs,
//! [`write()`] the reverse, and [`copy()`] writes some bars or beats alone.
//!
//! The language is Chris Walshaw's, as its standard 2.1 has it
//! (<https://abcnotation.com/wiki/abc:standard:v2.1>); this is our own
//! implementation. Where files in the wild differ from the standard we follow
//! what the programs that made them do. Strings and tunings, which the
//! standard leaves out, are written as abc2svg writes them. Design and
//! decisions: `docs/design.md`.
//!
//! It depends on the score model only, so that other programs than the plugin
//! can have it (the Obsidian plugin compiles it to WebAssembly).

mod bars;
mod book;
mod excerpt;
mod key;
mod length;
mod log;
mod lyrics;
mod marks;
mod pitch;
mod read;
mod text;
mod write;

use std::borrow::Cow;
use std::fmt;

use oxiguitar_model::Score;

pub use excerpt::{Part, excerpt};
pub use log::Entry;

/// The name this library signs its texts with (`I:abc-creator`), by which a
/// program can tell bars copied from OxiGuitar from any other text.
pub const CREATOR: &str = concat!("OxiGuitar ABC ", env!("CARGO_PKG_VERSION"));

/// A song of a text, as a list of them shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Its number in the text (`X:`), as written; it may be missing, and two
    /// songs may have the same.
    pub number: String,
    /// Its title.
    pub title: String,
}

impl fmt::Display for Listed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.number.is_empty() {
            write!(f, "{}. ", self.number)?;
        }
        f.write_str(if self.title.is_empty() {
            "Untitled"
        } else {
            &self.title
        })
    }
}

/// A score read from ABC.
#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    /// The score.
    pub score: Score,
    /// What the text asks not to be shown.
    pub hidden: Hidden,
    /// What the text says that the score can't hold.
    pub log: Vec<Entry>,
}

/// What a text asks not to be shown, for programs that draw it: a score says
/// how it sounds and reads, not what a drawing of it leaves out. A copy
/// ([`copy()`]) hides all of it, so that it looks like its bars alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hidden {
    /// The tempo it starts in: `%%printtempo 0`, or the text gives none and
    /// it is only OxiGuitar's usual one.
    pub tempo: bool,
    /// The numbers of the bars: `%%barnumbers -1`.
    pub bar_numbers: bool,
}

/// A score written as ABC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// The text.
    pub text: String,
    /// What the score holds that ABC can't.
    pub losses: Vec<Entry>,
}

/// Why a text can't be read, as a sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError(pub String);

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ReadError {}

/// The text of a file. ABC is UTF-8 now, and was Latin-1 for most of its life.
pub fn decode(data: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(data) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => Cow::Owned(data.iter().copied().map(char::from).collect()),
    }
}

/// The songs of a text, in its order. A text with none that is marked as one
/// (`X:`) is a single song.
pub fn songs(text: &str) -> Vec<Listed> {
    book::Book::of(text).songs()
}

/// Reads song `song` of a text, counted from 0, into a score.
pub fn read(text: &str, song: usize) -> Result<Imported, ReadError> {
    read::score(&book::Book::of(text), song)
}

/// Writes a score as ABC: one song, which is a whole file.
pub fn write(score: &Score) -> Written {
    write::text(score, None)
}

/// Some bars or beats of a song as a text that stands on its own. All that
/// they need is in it, and what the song doesn't show on them is hidden:
/// drawn, it is these bars and nothing else.
pub fn copy(score: &Score, part: &Part) -> Written {
    let (excerpt, shows_tempo) = excerpt::take(score, part);
    let hidden = Hidden {
        tempo: !shows_tempo,
        bar_numbers: true,
    };
    write::text(&excerpt, Some(hidden))
}
