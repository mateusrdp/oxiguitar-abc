// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! The contract suite: builds this crate as an `.oxp` file and checks it
//! through OxiGuitar's own plugin host, as the app would load it. `cargo
//! test` runs it with the rest.

use std::path::Path;

use oxiguitar_plugin::api::manifest::Manifest;
use oxiguitar_plugin::api::signature::Sniff;

fn manifest() -> Manifest {
    serde_json::from_str(include_str!("../manifest.json")).expect("the manifest reads")
}

fn recognises(data: &[u8]) -> bool {
    let sniff = Sniff::new(data);
    let manifest = manifest();
    manifest.formats[0]
        .signatures
        .iter()
        .any(|s| s.matches(&sniff))
}

#[test]
fn the_plugin_file_keeps_the_contract() {
    let crate_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let oxp = oxiguitar_plugin_test::build(crate_folder, env!("CARGO_PKG_NAME"), "abc", false)
        .expect("the .oxp file builds");
    let report = oxiguitar_plugin_test::check(&oxp);
    for passed in &report.passed {
        println!("ok    {passed}");
    }
    assert!(report.ok(), "failed: {:#?}", report.failed);
}

#[test]
fn abc_files_are_recognised() {
    for start in [
        "X:1\nT:Tune",
        "%abc-2.1\nX:1",
        "%%pagewidth 21cm\nX:1",
        "% My tunes\n\nX:1",
        "\u{feff}X: 1",
        "\u{feff}%abc",
        "\nX:1",
        "\r\nX:1",
        "\n\nX:1",
        "\r\n\r\nX:1",
        // The fields a songbook may start with (standard, 2.2.2).
        "A:Here",
        "B:My Book",
        "C:Me",
        "D:Disc",
        "F:url",
        "G:flute",
        "H:history",
        "I:linebreak $",
        "L:1/8",
        "M:6/8",
        "N:notes",
        "O:Ireland",
        "R:jig",
        "S:source",
        "U:T=!trill!",
        "Z:Me",
        // A tune whose title comes before its number.
        "T:Tune\nX:1",
    ] {
        assert!(recognises(start.as_bytes()), "{start}");
    }
    // What the plugin writes, it must open again.
    let empty = oxiguitar_abc::write(&oxiguitar_model::Score::new());
    assert!(recognises(empty.text.as_bytes()));
    assert!(recognises(include_bytes!("../fixtures/songbook.abc")));
    assert!(recognises(include_bytes!("../fixtures/two-guitars.abc")));
}

#[test]
fn other_files_are_left_alone() {
    for other in [
        &b"\x18FICHIER GUITAR PRO v5.00"[..],
        b"MThd",
        b"<?xml version=\"1.0\"?><score-partwise/>",
        b"PK\x03\x04",
        b"ptab",
        b"\\title \"alphaTex\"",
        b"%PDF-1.7",
        b"%!PS-Adobe-3.0",
        b"e|--0--3--|",
        b"Dear diary",
        b"",
    ] {
        assert!(!recognises(other), "{}", String::from_utf8_lossy(other));
    }
}

#[test]
fn copying_is_on_the_page_s_menu() {
    let manifest = manifest();
    let tool = &manifest.tools[0];
    assert_eq!(tool.id, oxiguitar_abc_plugin::COPY);
    assert_eq!(tool.menu.as_deref(), Some("Page"));
    // So it works while the song plays.
    assert!(!tool.edits);
}

/// The window is the one `src/chooser.rs` opens, and has what it sets and
/// hears.
#[test]
fn the_song_list_is_a_window() {
    let manifest = manifest();
    let view = &manifest.views[0];
    assert_eq!(view.id, oxiguitar_abc_plugin::chooser::VIEW);
    let file = include_str!("../ui/abc.slint");
    for part in [
        format!("export component {} inherits Window", view.component),
        "in property <[string]> songs;".to_owned(),
        "in-out property <int> picked;".to_owned(),
        "callback open(int);".to_owned(),
        "callback cancel();".to_owned(),
        "ComboBox".to_owned(),
    ] {
        assert!(file.contains(&part), "{part}");
    }
}
