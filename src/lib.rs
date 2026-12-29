// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The ABC plugin (`abc.oxp`, id `oxiguitar.abc`): reads and writes ABC
//! notation (`.abc`), asks which song to open when a file has several, and
//! copies bars and beats to the clipboard as ABC ("Copy as ABC", on the
//! page's right-click menu).
//!
//! The language is the [`oxiguitar_abc`] library's; this crate carries it
//! across the plugin interface. The host recognises the files from the
//! signatures in `manifest.json` (a field, a directive or a comment at the
//! start), without loading the plugin. Design and decisions:
//! `docs/design.md`.

pub mod chooser;

use std::borrow::Cow;

use chooser::{Answer, Chooser};
use oxiguitar_abc::{Entry, Listed, Part};
use oxiguitar_model::{Score, wire};
use oxiguitar_plugin::{
    Error, ErrorKind, FormatReader, FormatWriter, Host, Level, LogEntry, Plugin, Read, Selection,
    Tool, Ui, Value, Written, score,
};

/// The id of ABC files in `manifest.json`.
pub const ABC: &str = "abc";

/// The id of "Copy as ABC" in `manifest.json`.
pub const COPY: &str = "copy";

/// Reads ABC into OxiGuitar's own score, with its import log. `ask` is asked
/// which song to read when there are several; without an answer it is the
/// first.
pub fn read_score(
    data: &[u8],
    ask: impl FnOnce(&[Listed]) -> Answer,
) -> Result<(Score, Vec<LogEntry>), Error> {
    let text = decode(data);
    let songs = oxiguitar_abc::songs(&text);
    let song = match if songs.len() > 1 {
        ask(&songs)
    } else {
        Answer::NotAsked
    } {
        Answer::Song(song) => song,
        Answer::NotAsked => 0,
        Answer::None => return Err(invalid("no song was picked".to_owned())),
    };
    let imported = oxiguitar_abc::read(&text, song).map_err(|e| invalid(e.0))?;
    imported.score.check_structure().map_err(invalid)?;
    let mut log = entries(imported.log);
    if let others @ 1.. = songs.len().saturating_sub(1) {
        // A warning: saving over the file would lose them.
        log.push(LogEntry {
            level: Level::Warning,
            message: match others {
                1 => "the other song of the file is left out".to_owned(),
                _ => format!("the other {others} songs of the file are left out"),
            },
            place: String::new(),
            count: 1,
        });
    }
    Ok((imported.score, log))
}

/// ABC is UTF-8 now, and was Latin-1 for most of its life.
fn decode(data: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(data) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => Cow::Owned(data.iter().copied().map(char::from).collect()),
    }
}

/// Writes OxiGuitar's own score as ABC, with what the text can't hold.
pub fn write_score(score: &Score) -> (Vec<u8>, Vec<LogEntry>) {
    let written = oxiguitar_abc::write(score);
    (written.text.into_bytes(), entries(written.losses))
}

/// What "Copy as ABC" copies of a selection: bars as they are, beats alone
/// (ABC can hold a part of a bar), and a caret's bar.
pub fn part(selection: &Selection) -> Part {
    let range = |a: u32, b: u32| a.min(b) as usize..=a.max(b) as usize;
    match *selection {
        Selection::Caret { track, bar, .. } => Part::Bars {
            tracks: range(track, track),
            bars: range(bar, bar),
        },
        Selection::Beats {
            track,
            staff,
            voice,
            from,
            to,
        } => {
            let place = |p: oxiguitar_plugin::Position| (p.bar as usize, p.beat as usize);
            let (a, b) = (place(from), place(to));
            Part::Beats {
                track: track as usize,
                staff: staff as usize,
                voice: voice as usize,
                from: a.min(b),
                to: a.max(b),
            }
        }
        Selection::Bars {
            first_track,
            last_track,
            first_bar,
            last_bar,
        } => Part::Bars {
            tracks: range(first_track, last_track),
            bars: range(first_bar, last_bar),
        },
    }
}

/// What the footer says once `part` is copied, after the tool's name: what,
/// and what stayed out.
pub fn copied(part: &Part, losses: &[Entry]) -> String {
    let what = match part {
        Part::Bars { bars, .. } => match (bars.start() + 1, bars.end() + 1) {
            (first, last) if first == last => format!("bar {first}"),
            (first, last) => format!("bars {first} to {last}"),
        },
        Part::Beats { from, to, .. } => {
            let ((bar, beat), (last_bar, last_beat)) =
                ((from.0 + 1, from.1 + 1), (to.0 + 1, to.1 + 1));
            if from == to {
                format!("beat {beat} of bar {bar}")
            } else if bar == last_bar {
                format!("beats {beat} to {last_beat} of bar {bar}")
            } else {
                format!("beat {beat} of bar {bar} to beat {last_beat} of bar {last_bar}")
            }
        }
    };
    let mut out = format!("Copied {what}.");
    let lost = losses.iter().filter(|e| e.lost);
    let lost: Vec<&str> = lost.map(|e| e.message.as_str()).collect();
    if !lost.is_empty() {
        out.push_str(&format!(" Not everything fits: {}.", lost.join("; ")));
    }
    out
}

fn entries(log: Vec<Entry>) -> Vec<LogEntry> {
    log.into_iter()
        .map(|e| LogEntry {
            level: if e.lost { Level::Warning } else { Level::Info },
            message: e.message,
            place: e.place,
            count: e.count,
        })
        .collect()
}

/// A score or text that can't be used, as the interface carries it.
fn invalid(message: String) -> Error {
    Error {
        kind: ErrorKind::Invalid,
        message,
        offset: None,
        context: String::new(),
    }
}

/// The plugin.
#[derive(Debug)]
pub struct Abc {
    host: Host,
    chooser: Chooser,
}

impl Plugin for Abc {
    fn start(host: Host) -> Result<Abc, Error> {
        Ok(Abc {
            chooser: Chooser::new(host.clone()),
            host,
        })
    }

    fn reader(&self, format: &str) -> Option<&dyn FormatReader> {
        (format == ABC).then_some(self as &dyn FormatReader)
    }

    fn writer(&self, format: &str) -> Option<&dyn FormatWriter> {
        (format == ABC).then_some(self as &dyn FormatWriter)
    }

    fn tool(&self, tool: &str) -> Option<&dyn Tool> {
        (tool == COPY).then_some(self as &dyn Tool)
    }

    fn ui(&self) -> Option<&dyn Ui> {
        Some(self)
    }
}

impl FormatReader for Abc {
    fn read(&self, data: &[u8]) -> Result<Read, Error> {
        let (score, log) = read_score(data, |songs| self.chooser.ask(songs))?;
        Ok(Read {
            score: wire::to_wire(&score),
            log,
        })
    }
}

impl FormatWriter for Abc {
    fn write(&self, score: &score::Score) -> Result<Written, Error> {
        let score = wire::from_wire(score.clone()).map_err(invalid)?;
        let (data, losses) = write_score(&score);
        Ok(Written { data, losses })
    }
}

impl Tool for Abc {
    fn run(&self, _options: Option<&serde_json::Value>) -> Result<String, Error> {
        let (Some(selection), Some((_, score))) = (self.host.selection()?, self.host.score()?)
        else {
            return Ok("Open a score first, then select what to copy.".to_owned());
        };
        let score = wire::from_wire(score).map_err(invalid)?;
        let part = part(&selection);
        let written = oxiguitar_abc::copy(&score, &part);
        self.host.copy(&written.text)?;
        Ok(copied(&part, &written.losses))
    }
}

impl Ui for Abc {
    fn callback(&self, view: &str, callback: &str, args: Vec<Value>) -> Result<(), Error> {
        if view == chooser::VIEW {
            self.chooser.callback(callback, &args);
        }
        Ok(())
    }

    fn closed(&self, view: &str, _accepted: bool) -> Result<(), Error> {
        if view == chooser::VIEW {
            self.chooser.closed();
        }
        Ok(())
    }
}

oxiguitar_plugin::export_plugin!(Abc);
