# How to use it

## Check it is installed

**Tools → Plugins…** lists every plugin OxiGuitar found, with its version, and lets you switch any of them off. ABC should be there.

## Open an ABC file

**File → Open…** and pick an `.abc` file.

If the file has one song, it opens. If it is a songbook, OxiGuitar asks which song you want: pick it from the list and press **Open**. To open another one, open the file again.

![The list of a songbook's songs, over OxiGuitar](images/songbook.png)

Tunes seldom say which instrument they are for. When a tune names none, OxiGuitar gives it a guitar in standard tuning, so you get a tablature right away. As guitarists read them, the notes sound an octave lower than on a fiddle, and most tunes are then in the first positions. If a guitar can't play it, it gets a bass, or a piano. You can change that on the Track tab.

## Save as ABC

**File → Save As…** and pick ABC (`.abc`). A file you save has one song. **If you opened the song from a songbook, save it under another name**: saving over the songbook would replace it with that one song. OxiGuitar warns you before it does.

ABC was made for tunes, so a tablature loses some things. OxiGuitar lists them before saving. The usual ones:

- **Bends, vibrato, palm mutes, slides, let ring, the whammy bar** and most other guitar effects.
- **Swing**, and tempos that change little by little.
- **Chord diagrams.** The chords' names stay.
- **One loudness for a whole chord.**
- **Hammer-ons and pull-offs** become slurs.

The notes and the frets stay. Strings and tunings are written the way [abc2svg](https://chiselapp.com/user/moinejf/repository/abc2svg) does. Programs that don't know them show and play the right notes on a staff.

## Copy bars or beats as ABC

1. Select what you want: bars, on one track or several, or just some beats of one track.
2. Right-click the page and pick **Copy as ABC**.
3. Paste it wherever you write.

With nothing selected, you get the bar the caret is in. The line at the bottom of the window says what was copied. It works while the song plays, too.

![Some beats selected, and Copy as ABC on the right-click menu](images/copy.png)

The copy stands on its own: it starts with the tuning, the tempo, the meter and the key those bars have in the song. It has only their words and chords, and a note tied to one you didn't copy is struck again. The title stays behind.

### In an Obsidian note

With [OxiGuitar for Obsidian](https://github.com/mateusrdp/oxiguitar-obsidian), press Ctrl+V in your note and that's it: you see the bars or beats you copied, as a score.

You can also type ABC there yourself, between these two lines:

````text
```abc
K:G
GABc dedB | dedB dedB |
```
````

## What you'll see

- **A bar that is too short is shown in red**, as always in OxiGuitar. Tunes often start with half a bar and end with the other half: those are fine as they are, and so are the bars around a repeat.
- **A sharp or flat holds for the rest of the bar, in every octave.** That is what the standard says. When OxiGuitar saves, it writes a sign wherever another program could take it otherwise.
- **Looks are left out.** ABC files can also say how wide the page is or which font the title has. OxiGuitar lays out the page itself.
