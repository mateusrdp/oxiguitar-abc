# Credits

ABC isn't ours. **Chris Walshaw** made it and gave it to everyone, and the people of [abcnotation.com](https://abcnotation.com) have looked after it since. Thanks to them, and to everybody who typed in a tune so that others could play it, a great deal of traditional music is a click away. Thank you.

## What we follow

| Project | Authors | What we took | Licence |
| --- | --- | --- | --- |
| [The ABC standard 2.1](https://abcnotation.com/wiki/abc:standard:v2.1) | Chris Walshaw and the ABC community | The language | CC BY-NC-SA 3.0 |
| [abc2svg](https://chiselapp.com/user/moinejf/repository/abc2svg) | Jean-François Moine | How strings, tunings and a capo are written, and which string a note goes on when none is named. No code | LGPL-3.0 |
| [abcMIDI](https://github.com/sshlien/abcmidi) | James Allwright and Seymour Shlien | How a voice names its instrument (`%%MIDI`). No code | GPL-2.0-or-later |

## Code we use

| Project | Authors | What it does here | Licence |
| --- | --- | --- | --- |
| [OxiGuitar's plugin SDK](https://github.com/mateusrdp/oxiguitar) (`oxiguitar-plugin`, `oxiguitar-model`, and `oxiguitar-plugin-test` for the tests) | Mateus Rocha de Paula and the OxiGuitar contributors | The plugin interface and the score model | MIT OR Apache-2.0 for the interface and SDK; GPL-3.0-or-later for the model |
| [serde_json](https://github.com/serde-rs/json) | Erick Tryzelaar, David Tolnay and contributors | Reading the plugin's manifest | MIT OR Apache-2.0 |
| [Rust](https://www.rust-lang.org/) and its standard library | The Rust Project | Everything else | MIT OR Apache-2.0 |

## Tools

| Tool | Use |
| --- | --- |
| [abcjs](https://www.abcjs.net) by Paul Rosen and contributors, [abc2svg](https://chiselapp.com/user/moinejf/repository/abc2svg), [abcMIDI](https://github.com/sshlien/abcmidi) and [abcm2ps](https://github.com/lewdlime/abcm2ps) | Read the same tunes beside our reader while we wrote it, to compare. They aren't part of the plugin or its tests |
| [The Nottingham Music Database](https://abc.sourceforge.net/NMD/), by Eric Foxley and others, and the tunes of [The Session](https://thesession.org), kept by Jeremy Keith and its members | 57,000 tunes to try the reader on. None of them is in this repository |
| [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) and [libfuzzer-sys](https://github.com/rust-fuzz/libfuzzer) | Fuzzing the reader (`fuzz/`) |
| [mdBook](https://github.com/rust-lang/mdBook) | Builds this manual |
| [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) | Checks the licences of everything we build with |
