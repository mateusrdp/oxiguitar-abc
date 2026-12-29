# The ABC plugin: design

ABC is Chris Walshaw's way of writing music with letters. This plugin opens it in OxiGuitar, saves scores as it, and copies bars and beats as it.

Status: built (29 Dec 2026): the reader, the writer, the list of a songbook's songs, the copy tool, their tests and the workflows. Not released yet.

## Decided

- **ABC is back** (Mateus, 29 Dec 2026; dropped on 9 Nov 2026): reading, writing, and copying bars and beats.
- **One song at a time** (Mateus): a songbook opens with one of its songs, picked from a list in a combo box. Writing is one song too. There is no support for songbooks beyond that.
- **A copy goes straight into Obsidian** (Mateus): Ctrl+V in a note, with OxiGuitar for Obsidian.
- **The language is a library** (`crates/oxiguitar-abc`) that depends on `oxiguitar-model` alone. The plugin and OxiGuitar for Obsidian (WebAssembly) both use it.
- **Our own code**, after the standard 2.1 and, where it is silent, after what abc2midi, abcm2ps, abc2svg and abcjs do.
- **One plugin, one format, one tool, one window** (`oxiguitar.abc`, file `abc.oxp`, format and extension `abc`; tool `copy` in the page's menu; view `songs`).

## Recognising the files

The core picks a format by fixed bytes at the start of a file and doesn't fall back on another. A file is ABC when it starts with `X:`, with a field a songbook's header may have, with `T:`, with `%abc`, `%%` or `% `, or with `X:` or `%` after a byte order mark or up to two line ends. `%` alone would take PDF and PostScript files.

## The list of songs

OxiGuitar reads files on a thread of its own, and tells a plugin about its window on another. So `FormatReader::read` can show the window and wait for the answer: the file then opens with the song picked, in one step, as any file does. The core needs nothing for it.

- Each window ends in `Ui::closed`, however it ends, and only that wakes the reader. The button before it says which song. So news of one window can't be taken for the next one's.
- Cancel is an error ("no song was picked"): nothing opens, and the song that was open stays.
- Without a window (`show_view` fails: `oxiguitar-cli`, the contract suite), it is the first song.
- The songs left out are a warning in the log, so OxiGuitar warns before it saves over the songbook.
- OxiGuitar 1.0.0 and 1.0.1 don't end if they are closed while the list is open, and show the list behind their own window when a songbook is opened from the file manager. Both are fixed in the core (mateusrdp/oxiguitar#454).

## Reading

`book` finds the songs, `read/mod.rs` the fields and voices, `read/music.rs` the notes, `read/finish.rs` makes the score.

- **Nothing refuses a song.** ABC in the wild is full of odd signs, and a tune with one of them left out is better than none. What is left out is named with its line. Only a text without the song that was asked for is an error.
- **Limits**: 5,000 bars, 400,000 beats, 128 voices, numbers up to 4,096. A few characters could otherwise ask for any amount of memory.
- **Accidentals** reach the bar's end in every octave (the standard's default), or as `%%propagate-accidentals` says.
- **Strings.** `%%strtab` and `capo=` are abc2svg's. A note without a string goes on the free one with the lowest fret, from the lowest note up, as there. A song that names no strings keeps its pitches, and OxiGuitar finds the frets when it opens.
- **Instruments.** `%%MIDI program` and `%%MIDI channel 10`. A song that names no instrument, no strings and no clef but the treble is read as a guitarist reads it, an octave below the written pitch (`clef=treble-8`), if every note is on the guitar that way: at a fiddle's pitch most tunes would be past the twelfth fret. It is all voices or none, so that they stay as far apart as they are written. Otherwise the notes sound as written, on a guitar if its range holds them, else on a bass, else on a piano.
- **Octaves.** `clef=treble-8` sounds an octave below what is written, as in abc2midi and abcjs.
- **Short bars** at the song's start and end, and beside repeats, endings and double bars, last as long as their notes (`free_time`): folk tunes split a bar there. Anywhere else a short bar stays wrong, and red.
- **A repeat without its start** goes back to the last double bar, or to the song's start (standard, 4.8).
- **No meter** (`M:` missing): the length most bars have.
- **Beams** follow the spaces only where they differ from what OxiGuitar would do by itself.
- **Fields without a place in a score** (`O:`, `R:`, `S:` and more) are notices, "Rhythm: reel", and become fields again.

## Writing

What the reader makes of the text is the score again, wherever ABC can hold it, and the second text is the first one, character for character. The text is for people: lengths are counted in the unit that makes it shortest, and nothing is written that goes without saying.

- **Every program reads the right notes.** An accidental is written wherever a program that carries it over one octave only would play something else. Strings are in decorations (`!3s!`) that others pass over.
- **A string is named only where the rule above gives another.**
- **A voice is a line group of its own** (`V:1`, then `%%MIDI program` in the music): both abc2midi and abcjs take it there. Voices are numbered, since abc2midi needs that.
- **Endings end with a double bar line**, or other programs carry them on.

## Copying

A selection of beats is those beats: ABC can hold a part of a bar. `excerpt` makes a song of the part, with the tempo, meter, key, tuning and capo that hold where it starts. Ties that point outside are struck; words and chords from outside are dropped, and the header too.

Pasted into a note, a copy has to show those bars and nothing else, and still have all they need (as decided for alphaTex, 29 Dec 2026). So a tempo that the song doesn't show there is hidden with `%%printtempo 0`, and the bars' numbers with `%%barnumbers -1`, since they would start at 1. The library tells a program that draws the text what is hidden (`Hidden`).

`I:abc-creator OxiGuitar ABC …` signs the text. The Obsidian plugin knows a copy by it and puts it in a code block; any other text is pasted as it is. The clipboard holds plain ABC, without a code block, so that it works in every other program too.

## Tests

- `tests/language.rs`: what each part of the language reads as. `tests/read_write.rs`: scores and texts that come back the same, and the losses. `tests/copy.rs`: the copy tool. `tests/chooser.rs`: the list of songs, with a stand-in for OxiGuitar. `tests/damaged_files.rs` and `fuzz/`: damaged texts.
- **The corpus**, locally (`tests/corpus.rs`); `scripts/test-all.py` also saves every Guitar Pro file of it as ABC through the newest OxiGuitar.
- **57,093 tunes**, before the first push: the Nottingham Music Database (1,034) and The Session (56,059). All of them read, come back the same after they are written, and settle. Of the first, abcjs plays 978 with our notes and times, but for the guitar's octave. The other 56 are mostly repeats without a start: we go back to the last double bar, as the standard advises, and abcjs to the song's beginning. The rest are `|: || |:`, parts (`P:`) that start with an upbeat, and trills, which abcjs plays.
- **102 Guitar Pro files of the private corpus**, written as ABC and read: 97 play the same notes at the same times. In the other 5, a bar that is too short lasts as long as its notes, or two notes of the same sound share a tie.
