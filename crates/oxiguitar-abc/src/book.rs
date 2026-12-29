// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! A text as the songs it holds. A song starts at its `X:` field and ends at
//! an empty line; what stands before the first one and has fields of its own
//! is the file's header, which holds for every song; anything else is prose.

use crate::Listed;
use crate::text;

/// A line of a text, without its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Line<'a> {
    pub(crate) text: &'a str,
    /// Its number in the text, from 1.
    pub(crate) number: usize,
}

/// A text, taken apart into songs.
#[derive(Debug, Default)]
pub(crate) struct Book<'a> {
    /// The text says that it follows version 2.1 of the standard or a later
    /// one, which places lyrics in another way than older texts do.
    pub(crate) strict: bool,
    /// The lines of the file's header.
    pub(crate) header: Vec<Line<'a>>,
    /// The lines of each song, its `X:` field first.
    pub(crate) songs: Vec<Vec<Line<'a>>>,
}

impl<'a> Book<'a> {
    pub(crate) fn of(text: &'a str) -> Book<'a> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut book = Book {
            strict: follows_2_1(text),
            ..Book::default()
        };
        let marked = lines(text).any(|l| l.text.starts_with("X:"));
        let mut in_header = true;
        let mut in_song = false;
        // Text for the page, between %%begintext and %%endtext: it may hold
        // anything, empty lines too.
        let mut block: Option<&str> = None;
        for line in lines(text) {
            if let Some(name) = block {
                if directive(line.text, "%%end") == Some(name) {
                    block = None;
                }
                continue;
            }
            block = directive(line.text, "%%begin");
            if block.is_some() {
                continue;
            }
            if marked && line.text.starts_with("X:") {
                book.songs.push(vec![line]);
                (in_header, in_song) = (false, true);
            } else if !marked {
                // One song that isn't marked as such, in a note say: its
                // empty lines end nothing.
                if !line.text.trim().is_empty() {
                    if book.songs.is_empty() {
                        book.songs.push(Vec::new());
                    }
                    book.songs[0].push(line);
                }
            } else if line.text.trim().is_empty() {
                in_header &= book.header.is_empty();
                in_song = false;
            } else if in_song {
                if let Some(song) = book.songs.last_mut() {
                    song.push(line);
                }
            } else if in_header && (field(line.text).is_some() || line.text.starts_with('%')) {
                book.header.push(line);
            }
        }
        book
    }

    pub(crate) fn songs(&self) -> Vec<Listed> {
        self.songs.iter().map(|song| listed(song)).collect()
    }
}

/// The name after `start` at the start of a line: "text" of "%%begintext".
fn directive<'a>(line: &'a str, start: &str) -> Option<&'a str> {
    line.strip_prefix(start)?.split_whitespace().next()
}

fn listed(song: &[Line<'_>]) -> Listed {
    let of = |name: char| {
        let mut fields = song.iter().filter_map(|l| field(l.text));
        let found = fields.find(|(n, _)| *n == name);
        found.map_or("", |(_, value)| text::uncommented(value).trim())
    };
    Listed {
        number: of('X').to_owned(),
        title: text::decoded(of('T')),
    }
}

/// The field a line holds: its letter and its value.
pub(crate) fn field(line: &str) -> Option<(char, &str)> {
    let mut chars = line.chars();
    let name = chars
        .next()
        .filter(|c| c.is_ascii_alphabetic() || *c == '+')?;
    chars.as_str().strip_prefix(':').map(|value| (name, value))
}

/// The lines of a text, however its system ends them.
fn lines(text: &str) -> impl Iterator<Item = Line<'_>> {
    let end = if text.contains('\n') { '\n' } else { '\r' };
    text.split(end).enumerate().map(|(i, line)| Line {
        text: line.strip_suffix('\r').unwrap_or(line),
        number: i + 1,
    })
}

/// `%abc-2.1` on the first line, or a later version.
fn follows_2_1(text: &str) -> bool {
    let version = text.strip_prefix("%abc-").and_then(|t| {
        let end = t.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        let (major, minor) = t[..end].split_once('.')?;
        Some((major.parse::<u32>().ok()?, minor.parse::<u32>().ok()?))
    });
    version.is_some_and(|v| v >= (2, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(text: &str) -> Vec<String> {
        let songs = Book::of(text).songs();
        songs.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_songbook_is_its_songs() {
        let text = "%abc-2.1\nM:4/4\n\nSome words about them.\n\nX:1\nT:Kesh Jig, The % a jig\nK:G\nGAB|\n\nT:not a song\n\nX:22\r\nT:Caf\\'e\r\nK:D\r\nDEF|\r\n";
        assert_eq!(titles(text), ["1. Kesh Jig, The", "22. Café"]);
        let book = Book::of(text);
        assert!(book.strict);
        assert_eq!(book.header.len(), 2);
        assert_eq!(book.songs[1][0].number, 13);
        // The next song ends the one before it, empty line or not.
        assert_eq!(
            titles("X:1\nK:C\nX:\nT:\nK:C\n"),
            ["1. Untitled", "Untitled"]
        );
        assert_eq!(titles("X:1\rT:Old Mac\rK:C\rCDE|\r"), ["1. Old Mac"]);
    }

    #[test]
    fn a_text_that_marks_no_song_is_one() {
        let book = Book::of("K:G\nGAB|\n\nBAG|\n");
        assert_eq!(book.songs.len(), 1);
        assert_eq!(book.songs[0].len(), 3);
        assert!(Book::of("\n\n").songs.is_empty());
    }

    #[test]
    fn text_for_the_page_is_not_music() {
        let text =
            "%%begintext\nX:7\n\n%%endtext\nX:1\nT:A\n%%begintext\n\nwords\n%%endtext\nK:C\nC|\n";
        let book = Book::of(text);
        assert_eq!(book.songs.len(), 1);
        assert_eq!(book.songs[0].len(), 4);
    }

    #[test]
    fn versions() {
        assert!(follows_2_1("%abc-2.1\n"));
        assert!(follows_2_1("%abc-2.2\n"));
        assert!(!follows_2_1("%abc-2.0\n"));
        assert!(!follows_2_1("%abc\n"));
    }
}
