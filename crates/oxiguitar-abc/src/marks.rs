// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Decorations: `!trill!` and its like, and what each is in a score.

use oxiguitar_model::{
    Accent, Direction, Dynamic, Hairpin, NoteValue, Ornament, Pedal, StrokeDirection,
};

/// What a decoration asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    Staccato,
    Accent(Accent),
    Ornament(Ornament),
    Trill,
    Fermata,
    /// A finger of the left hand, 0 for the thumb.
    Finger(u8),
    /// The string a note is on, 1 for the highest.
    OnString(u8),
    /// A circle over the note: an open string, or a harmonic.
    Open,
    Pick(StrokeDirection),
    Arpeggio,
    Tremolo(NoteValue),
    Dynamic(Dynamic),
    HairpinStart(Hairpin),
    HairpinEnd,
    Direction(Direction),
    SlideIn,
    Pedal(Pedal),
    Muted,
    /// It says nothing to a player that isn't said otherwise.
    Nothing,
}

/// Every decoration we know. The first name of a mark is the one it is
/// written with. Those from `1s` on are not in the standard: abc2svg has the
/// strings, and abc2svg, abcm2ps and abcjs the rest.
const MARKS: &[(&str, Mark)] = &[
    (".", Mark::Staccato),
    ("staccato", Mark::Staccato),
    (">", Mark::Accent(Accent::Normal)),
    ("accent", Mark::Accent(Accent::Normal)),
    ("emphasis", Mark::Accent(Accent::Normal)),
    ("^", Mark::Accent(Accent::Heavy)),
    ("marcato", Mark::Accent(Accent::Heavy)),
    ("uppermordent", Mark::Ornament(Ornament::UpperMordent)),
    ("pralltriller", Mark::Ornament(Ornament::UpperMordent)),
    ("lowermordent", Mark::Ornament(Ornament::LowerMordent)),
    ("mordent", Mark::Ornament(Ornament::LowerMordent)),
    ("turn", Mark::Ornament(Ornament::Turn)),
    ("turnx", Mark::Ornament(Ornament::Turn)),
    ("invertedturn", Mark::Ornament(Ornament::InvertedTurn)),
    ("invertedturnx", Mark::Ornament(Ornament::InvertedTurn)),
    ("trill", Mark::Trill),
    ("trill(", Mark::Trill),
    ("trill)", Mark::Nothing),
    ("fermata", Mark::Fermata),
    ("invertedfermata", Mark::Fermata),
    ("thumb", Mark::Finger(0)),
    ("1", Mark::Finger(1)),
    ("2", Mark::Finger(2)),
    ("3", Mark::Finger(3)),
    ("4", Mark::Finger(4)),
    ("open", Mark::Open),
    ("0", Mark::Nothing),
    ("upbow", Mark::Pick(StrokeDirection::Up)),
    ("downbow", Mark::Pick(StrokeDirection::Down)),
    ("arpeggio", Mark::Arpeggio),
    ("ppp", Mark::Dynamic(Dynamic::PPP)),
    ("pppp", Mark::Dynamic(Dynamic::PPP)),
    ("pp", Mark::Dynamic(Dynamic::PP)),
    ("p", Mark::Dynamic(Dynamic::P)),
    ("mp", Mark::Dynamic(Dynamic::MP)),
    ("mf", Mark::Dynamic(Dynamic::MF)),
    ("f", Mark::Dynamic(Dynamic::F)),
    ("ff", Mark::Dynamic(Dynamic::FF)),
    ("fff", Mark::Dynamic(Dynamic::FFF)),
    ("ffff", Mark::Dynamic(Dynamic::FFF)),
    ("<(", Mark::HairpinStart(Hairpin::Crescendo)),
    ("crescendo(", Mark::HairpinStart(Hairpin::Crescendo)),
    (">(", Mark::HairpinStart(Hairpin::Decrescendo)),
    ("diminuendo(", Mark::HairpinStart(Hairpin::Decrescendo)),
    ("<)", Mark::HairpinEnd),
    ("crescendo)", Mark::HairpinEnd),
    (">)", Mark::HairpinEnd),
    ("diminuendo)", Mark::HairpinEnd),
    ("segno", Mark::Direction(Direction::Segno)),
    ("coda", Mark::Direction(Direction::Coda)),
    ("D.S.", Mark::Direction(Direction::DalSegno)),
    ("D.C.", Mark::Direction(Direction::DaCapo)),
    ("dacapo", Mark::Direction(Direction::DaCapo)),
    ("dacoda", Mark::Direction(Direction::ToCoda)),
    ("fine", Mark::Direction(Direction::Fine)),
    ("slide", Mark::SlideIn),
    ("1s", Mark::OnString(1)),
    ("2s", Mark::OnString(2)),
    ("3s", Mark::OnString(3)),
    ("4s", Mark::OnString(4)),
    ("5s", Mark::OnString(5)),
    ("6s", Mark::OnString(6)),
    ("7s", Mark::OnString(7)),
    ("8s", Mark::OnString(8)),
    ("9s", Mark::OnString(9)),
    ("D.C.alfine", Mark::Direction(Direction::DaCapoAlFine)),
    ("D.C.alcoda", Mark::Direction(Direction::DaCapoAlCoda)),
    ("D.S.alfine", Mark::Direction(Direction::DalSegnoAlFine)),
    ("D.S.alcoda", Mark::Direction(Direction::DalSegnoAlCoda)),
    ("/", Mark::Tremolo(NoteValue::Eighth)),
    ("//", Mark::Tremolo(NoteValue::Sixteenth)),
    ("///", Mark::Tremolo(NoteValue::ThirtySecond)),
    ("ped", Mark::Pedal(Pedal::Down)),
    ("ped-up", Mark::Pedal(Pedal::Up)),
    ("style=x", Mark::Muted),
];

/// The letters that stand for decorations until a text says otherwise.
pub(crate) const LETTERS: [(char, &str); 10] = [
    ('~', "!roll!"),
    ('H', "!fermata!"),
    ('L', "!accent!"),
    ('M', "!lowermordent!"),
    ('O', "!coda!"),
    ('P', "!uppermordent!"),
    ('S', "!segno!"),
    ('T', "!trill!"),
    ('u', "!upbow!"),
    ('v', "!downbow!"),
];

/// What the decoration `name` asks for.
pub(crate) fn mark(name: &str) -> Option<Mark> {
    let found = MARKS.iter().find(|(n, _)| *n == name);
    found.map(|(_, mark)| *mark)
}

/// A mark as it is written before its note; `None` where ABC has no sign.
pub(crate) fn text(mark: Mark) -> Option<String> {
    let (name, _) = MARKS.iter().find(|(_, m)| *m == mark)?;
    Some(match *name {
        "." => ".".to_owned(),
        name => format!("!{name}!"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mark_reads_back() {
        for (_, wanted) in MARKS {
            let written = text(*wanted).unwrap();
            assert_eq!(mark(written.trim_matches('!')), Some(*wanted), "{written}");
        }
        assert_eq!(text(Mark::OnString(3)).as_deref(), Some("!3s!"));
        assert_eq!(text(Mark::Tremolo(NoteValue::Quarter)), None);
        assert_eq!(mark("roll"), None);
    }

    #[test]
    fn the_letters_stand_for_decorations() {
        for (letter, meaning) in LETTERS {
            let known = mark(meaning.trim_matches('!')).is_some();
            assert_eq!(known, letter != '~', "{letter}");
        }
    }
}
