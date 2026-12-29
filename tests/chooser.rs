// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Opening a songbook: the plugin asks which song in a window of its own and
//! waits, as OxiGuitar has it do. A stand-in for OxiGuitar opens the window
//! and presses its buttons from another thread.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use oxiguitar_abc_plugin::{ABC, Abc, chooser::VIEW};
use oxiguitar_plugin::api::message::{HostAnswer, HostRequest};
use oxiguitar_plugin::{Error, ErrorKind, Host, HostServices, Level, Plugin, Read, Value};

const SONGBOOK: &[u8] = include_bytes!("../fixtures/songbook.abc");
const ONE_SONG: &[u8] = include_bytes!("../fixtures/two-guitars.abc");

#[derive(Debug, PartialEq)]
enum Done {
    Set(Vec<(String, Value)>),
    Shown,
    Closed,
}

/// OxiGuitar's side: it tells the test what the plugin asked for.
struct Window(Mutex<Sender<Done>>);

impl HostServices for Window {
    fn request(&self, request: HostRequest<'_>) -> Result<HostAnswer<'static>, Error> {
        let done = match request {
            HostRequest::SetView { view, properties } if view == VIEW => Done::Set(properties),
            HostRequest::ShowView { view } if view == VIEW => Done::Shown,
            HostRequest::CloseView { view } if view == VIEW => Done::Closed,
            other => panic!("the plugin asked for {other:?}"),
        };
        self.0.lock().unwrap().send(done).unwrap();
        Ok(HostAnswer::Done)
    }
}

fn plugin() -> (Arc<Abc>, Receiver<Done>) {
    let (tx, rx) = channel();
    let host = Host::new(Arc::new(Window(Mutex::new(tx))));
    (Arc::new(Abc::start(host).unwrap()), rx)
}

/// Opens the songbook while `user` does something with the window.
fn open(user: impl FnOnce(&Abc, &Receiver<Done>)) -> Result<Read, Error> {
    let (plugin, asked) = plugin();
    let reading = {
        let plugin = plugin.clone();
        thread::spawn(move || plugin.reader(ABC).unwrap().read(SONGBOOK))
    };
    let Ok(Done::Set(properties)) = asked.recv() else {
        panic!("the window has nothing to show");
    };
    let songs = properties.iter().find(|(name, _)| name == "songs").unwrap();
    let Value::List(names) = &songs.1 else {
        panic!("{songs:?}");
    };
    assert_eq!(names.len(), 4);
    assert_eq!(
        names[2],
        Value::String("3. Borrow Checker's Lullaby".into())
    );
    assert_eq!(asked.recv(), Ok(Done::Shown));
    user(&plugin, &asked);
    reading.join().unwrap()
}

/// A button of the window, which then closes as OxiGuitar closes it.
fn press(plugin: &Abc, asked: &Receiver<Done>, callback: &str, args: Vec<Value>) {
    let ui = plugin.ui().unwrap();
    ui.callback(VIEW, callback, args).unwrap();
    assert_eq!(asked.recv(), Ok(Done::Closed));
    ui.closed(VIEW, false).unwrap();
}

#[test]
fn the_song_that_was_picked_opens() {
    let read =
        open(|plugin, asked| press(plugin, asked, "open", vec![Value::Number(2.0)])).unwrap();
    assert_eq!(read.score.info.title, "Borrow Checker's Lullaby");
    // Saving over the file would lose the others.
    let left = read.log.iter().find(|e| e.message.contains("3 songs"));
    assert_eq!(left.unwrap().level, Level::Warning);
}

#[test]
fn no_song_opens_when_none_is_picked() {
    for user in [
        |plugin: &Abc, asked: &Receiver<Done>| press(plugin, asked, "cancel", vec![]),
        // The window closed by its own button, or because OxiGuitar did.
        |plugin: &Abc, _: &Receiver<Done>| plugin.ui().unwrap().closed(VIEW, false).unwrap(),
    ] {
        let error = open(user).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Invalid, "the file is not at fault");
        assert_eq!(error.message, "no song was picked");
    }
}

#[test]
fn a_file_with_one_song_asks_nothing() {
    let (plugin, asked) = plugin();
    let read = plugin.reader(ABC).unwrap().read(ONE_SONG).unwrap();
    assert_eq!(read.score.info.title, "Two Guitars and a Kit");
    assert_eq!(read.log, []);
    assert!(asked.try_recv().is_err());
}

#[test]
fn without_a_window_the_first_song_opens() {
    let plugin = Abc::start(Host::detached()).unwrap();
    let read = plugin.reader(ABC).unwrap().read(SONGBOOK).unwrap();
    assert_eq!(read.score.info.title, "The Rusty Crab");
    assert!(read.log.iter().any(|e| e.message.contains("3 songs")));
}

/// Two files at once ask one after the other, each with its own answer.
#[test]
fn two_songbooks_ask_in_turn() {
    let (plugin, asked) = plugin();
    let reading: Vec<_> = (0..2)
        .map(|_| {
            let plugin = plugin.clone();
            thread::spawn(move || plugin.reader(ABC).unwrap().read(SONGBOOK).unwrap())
        })
        .collect();
    for song in [1.0, 3.0] {
        assert!(matches!(asked.recv(), Ok(Done::Set(_))));
        assert_eq!(asked.recv(), Ok(Done::Shown));
        press(&plugin, &asked, "open", vec![Value::Number(song)]);
    }
    let mut titles: Vec<_> = reading
        .into_iter()
        .map(|r| r.join().unwrap().score.info.title)
        .collect();
    titles.sort();
    assert_eq!(titles, ["Notes Without a Home", "Walking the Lifetimes"]);
}
