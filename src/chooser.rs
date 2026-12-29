// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The window that asks which song of a songbook to open, drawn by
//! `ui/abc.slint`.
//!
//! OxiGuitar reads files off the thread its windows live on, and calls a
//! plugin's window back on a third one. So the reader can wait here for the
//! answer, and the file opens with the song picked, as any file does.

use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};

use oxiguitar_abc::Listed;
use oxiguitar_plugin::{Error, Host, Value};

/// The window's id in `manifest.json`.
pub const VIEW: &str = "songs";

/// What the user made of the list of songs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Open this song, counted from 0.
    Song(usize),
    /// Open none: Cancel, or the window was closed.
    None,
    /// Nobody was asked: there is no window here (a command line, a test).
    NotAsked,
}

/// The window while it is open.
#[derive(Debug)]
struct Open {
    picked: Option<usize>,
    /// Where the reader waits.
    answer: Sender<Option<usize>>,
}

/// The window's side in the plugin.
#[derive(Debug)]
pub struct Chooser {
    host: Host,
    open: Mutex<Option<Open>>,
    /// Held while asking: there is one window, so files read at the same time
    /// ask one after the other.
    asking: Mutex<()>,
}

impl Chooser {
    /// A chooser that shows its window through `host`.
    pub fn new(host: Host) -> Chooser {
        Chooser {
            host,
            open: Mutex::new(None),
            asking: Mutex::new(()),
        }
    }

    /// Asks which of `songs` to open, and waits for the answer.
    pub fn ask(&self, songs: &[Listed]) -> Answer {
        let _asking = self.asking.lock().unwrap_or_else(|e| e.into_inner());
        let (answer, answered) = channel();
        *self.open() = Some(Open {
            picked: None,
            answer,
        });
        if self.show(songs).is_err() {
            *self.open() = None;
            return Answer::NotAsked;
        }
        match answered.recv() {
            Ok(Some(song)) if song < songs.len() => Answer::Song(song),
            _ => Answer::None,
        }
    }

    fn show(&self, songs: &[Listed]) -> Result<(), Error> {
        let names = songs.iter().map(|s| Value::String(s.to_string()));
        let properties = vec![
            ("songs".to_owned(), Value::List(names.collect())),
            ("picked".to_owned(), Value::Number(0.0)),
        ];
        self.host.set_view(VIEW, properties)?;
        self.host.show_view(VIEW)
    }

    /// A button of the window. The answer waits for the window to have
    /// closed: each window then answers once, and the news of its end can't
    /// be taken for the end of the next one.
    pub fn callback(&self, callback: &str, args: &[Value]) {
        if let ("open", [Value::Number(song)]) = (callback, args)
            && let Some(open) = self.open().as_mut()
        {
            open.picked = Some(*song as usize);
        }
        if self.host.close_view(VIEW).is_err() {
            self.closed();
        }
    }

    /// The window is gone, by one of its buttons or without them.
    pub fn closed(&self) {
        if let Some(open) = self.open().take() {
            // Nobody listens once the reader has gone.
            let _ = open.answer.send(open.picked);
        }
    }

    fn open(&self) -> std::sync::MutexGuard<'_, Option<Open>> {
        self.open.lock().unwrap_or_else(|e| e.into_inner())
    }
}
