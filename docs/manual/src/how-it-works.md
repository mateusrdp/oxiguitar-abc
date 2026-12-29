# Architecture and strategy

The reader and the writer are our own code. They follow the [ABC standard, version 2.1](https://abcnotation.com/wiki/abc:standard:v2.1). Real files are often older than the standard, or bend it, so where it leaves a question open we look at what the programs do that people write their tunes with: abc2midi, abcm2ps, abc2svg and abcjs.

The language is a library of its own in this repository (`crates/oxiguitar-abc`). It knows OxiGuitar's score and nothing else, so other programs can have it too: OxiGuitar for Obsidian runs it inside the note-taking app. The plugin around it (`src/lib.rs`) connects it to OxiGuitar.

Opening a file takes three steps:

1. **The songs** (`book.rs`). The text is cut into songs. When there are several, the plugin shows the list in a window of its own and waits for your answer (`src/chooser.rs`).
2. **The voices** (`read/`). The song you picked is read letter by letter, each voice into bars of its own, with the meter, the key and the length that hold at that place.
3. **The score** (`read/finish.rs`). The voices become tracks and staves, the notes find their strings, and the words their notes.

Saving (`write/`) goes the other way. The rule it follows: what the reader makes of the text must be the score again. A copy of some bars or beats is made into a small song of its own first (`excerpt.rs`) and then written like any other.

## Current limitations

- **One song at a time.** You can't add a song to a songbook or change one in it.
- **Files that start in an unusual way** aren't recognised. OxiGuitar picks the plugin by how a file starts: with `X:` or another header line, a line starting with `%`, or up to two empty lines before them.
- **The order of the parts** (`P:ABAB` in the header) isn't followed. The parts are there, once each, with their names.
- **Macros** (`m:`) and symbol lines (`s:`) are left out, and named.
- **Rolls and other Irish ornaments** are left out, since OxiGuitar has no sign for them.
- **Voices that move from one staff to another** stay where they start.
- **Characters** are read as UTF-8 or Latin-1.

## Left out on purpose

- **Downloading tunes.** OxiGuitar never goes online by itself. Save the tune from your favourite site and open the file.

## Where you can help

- **A tune that other programs show and OxiGuitar doesn't**, or shows differently. Send it if it's yours to share.
- **Your tradition's habits.** ABC is written in many ways. If yours reads oddly, tell us what it should look like.

Every change needs its tests and a row on the [Features](features.md) page; the [Testing](testing.md) page says how to run them.
