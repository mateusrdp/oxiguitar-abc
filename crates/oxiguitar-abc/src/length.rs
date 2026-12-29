// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Lengths. ABC writes any fraction of a note; a score has note values, dots
//! and tuplets, so a length may take several notes, tied.

use oxiguitar_model::{Duration, NoteValue, Ratio, Tuplet};

/// The note values, longest first.
pub(crate) const VALUES: [NoteValue; 10] = [
    NoteValue::DoubleWhole,
    NoteValue::Whole,
    NoteValue::Half,
    NoteValue::Quarter,
    NoteValue::Eighth,
    NoteValue::Sixteenth,
    NoteValue::ThirtySecond,
    NoteValue::SixtyFourth,
    NoteValue::OneTwentyEighth,
    NoteValue::TwoFiftySixth,
];

/// The longest length that is taken apart, in whole notes: longer ones are
/// mistakes, and would ask for thousands of notes.
const LONGEST: i64 = 64;

pub(crate) fn ratio(numerator: i64, denominator: i64) -> Ratio {
    Ratio::new(numerator, denominator).unwrap_or(Ratio::ONE)
}

/// The note value of exactly this length with up to three dots.
fn exact(length: Ratio) -> Option<Duration> {
    VALUES.iter().find_map(|value| {
        (0..=3).find_map(|dots| {
            let duration = Duration {
                dots,
                ..Duration::new(*value)
            };
            (duration.length() == Some(length)).then_some(duration)
        })
    })
}

/// The durations that last `length` together, longest first. `None` where no
/// note values do.
pub(crate) fn durations(length: Ratio) -> Option<Vec<Duration>> {
    if length <= Ratio::ZERO || length > Ratio::from_integer(LONGEST) {
        return None;
    }
    // A third of a note is a note of a triplet, a fifth one of a quintuplet.
    let odd = length.denom() >> length.denom().trailing_zeros();
    let tuplet = if odd > 1 {
        let notes = u8::try_from(odd).ok()?;
        Some(Tuplet {
            notes,
            in_time_of: 1 << notes.ilog2(),
        })
    } else {
        None
    };
    let mut rest = match tuplet {
        Some(t) => length.checked_div(t.factor()?)?,
        None => length,
    };
    let mut out = Vec::new();
    while rest > Ratio::ZERO {
        let next = exact(rest).or_else(|| {
            let fits = VALUES.iter().find(|v| v.length() <= rest)?;
            Some(Duration::new(*fits))
        })?;
        rest = rest.checked_sub(next.length()?)?;
        out.push(Duration {
            tuplets: tuplet.into_iter().collect(),
            ..next
        });
    }
    Some(out)
}

/// A length as the number after a note: nothing for the unit itself, `2`,
/// `3/2`, `/`.
pub(crate) fn multiple(length: Ratio, unit: Ratio) -> String {
    let Some(times) = length.checked_div(unit) else {
        return String::new();
    };
    match (times.numer(), times.denom()) {
        (1, 1) => String::new(),
        (n, 1) => n.to_string(),
        (1, 2) => "/".to_owned(),
        (1, d) => format!("/{d}"),
        (n, d) => format!("{n}/{d}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spelled(n: i64, d: i64) -> Option<Vec<(NoteValue, u8, Option<u8>)>> {
        let all = durations(ratio(n, d))?;
        Some(
            all.iter()
                .map(|d| (d.value, d.dots, d.tuplets.first().map(|t| t.notes)))
                .collect(),
        )
    }

    #[test]
    fn a_length_is_as_few_notes_as_it_can_be() {
        use NoteValue::{Eighth, Half, Quarter, Sixteenth, Whole};
        assert_eq!(spelled(1, 4), Some(vec![(Quarter, 0, None)]));
        assert_eq!(spelled(7, 8), Some(vec![(Half, 2, None)]));
        assert_eq!(
            spelled(5, 8),
            Some(vec![(Half, 0, None), (Eighth, 0, None)])
        );
        assert_eq!(
            spelled(19, 16),
            Some(vec![(Whole, 0, None), (Eighth, 1, None)])
        );
        assert_eq!(spelled(1, 12), Some(vec![(Eighth, 0, Some(3))]));
        assert_eq!(spelled(1, 20), Some(vec![(Sixteenth, 0, Some(5))]));
        assert_eq!(spelled(1, 4096), None);
        assert_eq!(spelled(0, 1), None);
        assert_eq!(spelled(9999, 1), None);
    }

    #[test]
    fn multiples_of_the_unit() {
        let text = |n, d| multiple(ratio(n, d), ratio(1, 8));
        assert_eq!(
            [
                text(1, 8),
                text(1, 4),
                text(3, 16),
                text(1, 16),
                text(1, 32)
            ],
            ["", "2", "3/2", "/", "/4"]
        );
    }
}
