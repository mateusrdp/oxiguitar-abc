# oxiguitar-abc

The ABC plugin for [OxiGuitar](https://github.com/mateusrdp/oxiguitar), a free, open-source guitar tablature and score viewer, editor and player for Windows, macOS and Linux. With it OxiGuitar opens and saves ABC notation, and copies bars and beats as ABC.

In plain words: [ABC](https://abcnotation.com) is a way to write a tune with letters. `C D E F | G2 G2 |` is a melody anyone can type into an email, and more than a hundred thousand folk tunes are shared that way. This plugin reads and writes it. The [manual](https://mateusrdp.github.io/oxiguitar-abc/) says how to use it.

| Plugin file | Id | Reads | Writes |
| --- | --- | --- | --- |
| `abc.oxp` | `oxiguitar.abc` | ABC (.abc), one song of a songbook at a time | ABC (.abc), one song |

![The plugin's window over OxiGuitar: the file has 4 songs, and the open list shows their numbers and titles](docs/manual/src/images/songbook.png)

**Opening.** Titles, keys and modes, meters, tempos, repeats and endings; several voices; chord symbols and lyrics; grace notes, tuplets, ornaments and dynamics; drums; and tablature, with any tuning and a capo. A tune that names no instrument gets a guitar if a guitar can play it, so you have its tablature right away. If the file is a songbook, OxiGuitar asks which song you want. What it has no place for is named in the import log.

**Saving.** One song, in a text made to be read and changed. Other ABC programs show and play it: we compared the notes with what abc2midi and abcjs make of them. What ABC can't hold, such as bends and palm mutes, is named before saving.

![OxiGuitar with some beats of a song selected, the page's right-click menu open and "Copy as ABC" in it](docs/manual/src/images/copy.png)

**Copying.** Select some bars or a few beats, right-click the page and pick **Copy as ABC**. This is what the clipboard has then:

```text
X:1
T:
I:abc-creator OxiGuitar ABC 1.0.0
%%printtempo 0
%%barnumbers -1
M:4/4
L:1/8
Q:1/4=192
V:1 clef=treble-8
%%strtab E,A,DGBe
K:G
V:1
%%MIDI program 25
"D"DFAd |]
```

The copy stands on its own. In an [Obsidian](https://github.com/mateusrdp/oxiguitar-obsidian) note, press Ctrl+V and you see those bars or beats as a score, and nothing else.

It needs OxiGuitar 1.0 or later.

[docs/design.md](docs/design.md) says what is read and how, what is left out, and why.

## Manual

The manual is at <https://mateusrdp.github.io/oxiguitar-abc/>. Its source is in [docs/manual](docs/manual). It covers what the plugin is for, how it works, what it needs and how to install it.

## Install

Every [release](https://github.com/mateusrdp/oxiguitar-abc/releases) holds a zip per system (Linux x86_64 and ARM64, Windows x86_64 and ARM64, macOS), a `.deb` and an `.rpm` for Linux, a per-user installer for Windows (no administrator needed), a `.pkg` for macOS, and a `SHA256SUMS` file. The [manual's install page](https://mateusrdp.github.io/oxiguitar-abc/install.html) says which one to use and how to keep it updated.

You can also copy `abc.oxp` from a zip into OxiGuitar's plugin folder by hand ([Installing](https://mateusrdp.github.io/oxiguitar-abc/install.html)).

Found a tune it reads wrongly? Please [open an issue](https://github.com/mateusrdp/oxiguitar-abc/issues/new) with the text if you can share it.

## Testing

Every test, with one command (`--corpus DIR` adds your own files):

```sh
python3 scripts/test-all.py
```

## Build and test

Rust 1.99 or later from [rustup](https://rustup.rs). The plugin SDK and the score model come from OxiGuitar's repository by its git tag (`v1.0.0`); nothing of OxiGuitar's is on crates.io. The reader and the writer are our own code.

```sh
cargo test --workspace      # the language, and the plugin as an .oxp file
./build-oxp.sh              # dist/abc-VERSION-SYSTEM-ARCH.oxp
python3 scripts/test-all.py --corpus DIR   # every test on your own files, as the manual's Testing page says
```

What is where:

- `crates/oxiguitar-abc/`: the language, as a library that needs only OxiGuitar's score model. `book.rs` finds the songs of a text; `read/` makes a score of one; `write/` makes text of a score; `excerpt.rs` makes a song of some bars or beats; the rest are the parts of the language both ways (`key.rs`, `pitch.rs`, `length.rs`, `marks.rs`, `lyrics.rs`, `text.rs`).
- `src/lib.rs`: the plugin, with "Copy as ABC". `src/chooser.rs` and `ui/abc.slint`: the window that asks which song to open.
- `fixtures/`: songs written for the tests, a songbook among them.
- `fuzz/`: a fuzz target for the reader ([fuzz/README.md](fuzz/README.md)).

## Releases

The maintainer releases with the Release button in oxiguitar-packages: it bumps the version, merges `develop` into `main` and tags it. [`release.yml`](.github/workflows/release.yml) then builds the plugin for every system with the packages' reusable plugin-release workflow, makes the packages and a draft release; publishing the draft starts [`publish.yml`](.github/workflows/publish.yml), which tells the package repositories. Every pull request gets a `.deb` for x86_64 as a test build, kept for 14 days under its Release run.

## Credits

ABC notation is Chris Walshaw's, and its standard is kept by the community at [abcnotation.com](https://abcnotation.com). The way strings and tunings are written is Jean-François Moine's, from [abc2svg](https://chiselapp.com/user/moinejf/repository/abc2svg). Built on OxiGuitar's plugin SDK. Thank you to all of them. The manual's [Credits](https://mateusrdp.github.io/oxiguitar-abc/credits.html) page has the full list.

## Licence

GPL-3.0-or-later. See LICENSE.
Contributions are welcome under the same terms; see
[CONTRIBUTING.md](CONTRIBUTING.md).
