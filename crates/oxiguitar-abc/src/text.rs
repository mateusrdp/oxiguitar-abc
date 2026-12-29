// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Mateus Rocha de Paula and the OxiGuitar contributors

//! Texts inside ABC: comments, and the three ways of writing characters
//! beyond ASCII (standard 2.1, 8.2).

/// Letters with accents: the sign that asks for one, the letters it takes and
/// what they become.
const ACCENTS: [(char, &str, &str); 11] = [
    ('`', "AEIOUaeiou", "ÀÈÌÒÙàèìòù"),
    ('\'', "AEIOUYaeiouy", "ÁÉÍÓÚÝáéíóúý"),
    ('^', "AEIOUaeiou", "ÂÊÎÔÛâêîôû"),
    ('~', "ANOano", "ÃÑÕãñõ"),
    ('"', "AEIOUYaeiouy", "ÄËÏÖÜŸäëïöüÿ"),
    ('c', "Cc", "Çç"),
    ('A', "A", "Å"),
    ('a', "a", "å"),
    ('/', "Oo", "Øø"),
    ('u', "AEGaeg", "ĂĔĞăĕğ"),
    ('v', "SZCsczr", "ŠŽČščžř"),
];

const DOUBLE_ACUTE: (&str, &str) = ("OUou", "ŐŰőű");

/// The names HTML has for the same accents, and the few other characters
/// that ABC texts use by name.
const ENTITY_ACCENTS: [(&str, char); 7] = [
    ("grave", '`'),
    ("acute", '\''),
    ("circ", '^'),
    ("tilde", '~'),
    ("uml", '"'),
    ("cedil", 'c'),
    ("slash", '/'),
];
const ENTITIES: [(&str, &str); 9] = [
    ("amp", "&"),
    ("quot", "\""),
    ("lt", "<"),
    ("gt", ">"),
    ("nbsp", " "),
    ("copy", "©"),
    ("aring", "å"),
    ("Aring", "Å"),
    ("szlig", "ß"),
];

/// A line without the comment at its end.
pub(crate) fn uncommented(line: &str) -> &str {
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if c == '%' && !escaped {
            return &line[..i];
        }
        escaped = c == '\\' && !escaped;
    }
    line
}

fn accented(sign: char, letter: char) -> Option<char> {
    let among = |plain: &str, marked: &str| {
        let at = plain.chars().position(|c| c == letter)?;
        marked.chars().nth(at)
    };
    if sign == 'H' {
        return among(DOUBLE_ACUTE.0, DOUBLE_ACUTE.1);
    }
    let rows = ACCENTS.iter().filter(|(s, ..)| *s == sign);
    rows.filter_map(|(_, plain, marked)| among(plain, marked))
        .next()
}

/// A text as it reads.
pub(crate) fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['\\', '&']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (character, length) = if rest.starts_with('\\') {
            escape(rest)
        } else {
            entity(rest)
        };
        out.push_str(&character);
        rest = &rest[length..];
    }
    out.push_str(rest);
    out
}

/// What a text that starts with a backslash starts with, and how many bytes
/// say so.
fn escape(text: &str) -> (String, usize) {
    let mut chars = text.chars().skip(1);
    let Some(sign) = chars.next() else {
        return ("\\".to_owned(), 1);
    };
    let digits = match sign {
        'u' => 4,
        'U' => 8,
        _ => 0,
    };
    let code = text.get(2..2 + digits).filter(|_| digits > 0);
    if let Some(c) = code
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .and_then(char::from_u32)
    {
        return (c.to_string(), 2 + digits);
    }
    if let Some(letter) = chars.next() {
        let length = 1 + sign.len_utf8() + letter.len_utf8();
        let ligature = match (sign, letter) {
            ('s', 's') => Some("ß"),
            ('A', 'E') => Some("Æ"),
            ('a', 'e') => Some("æ"),
            ('O', 'E') => Some("Œ"),
            ('o', 'e') => Some("œ"),
            _ => None,
        };
        if let Some(ligature) = ligature {
            return (ligature.to_owned(), length);
        }
        if let Some(c) = accented(sign, letter) {
            return (c.to_string(), length);
        }
    }
    // Any other character stands for itself: \\, \%, \&.
    (sign.to_string(), 1 + sign.len_utf8())
}

/// The same for an ampersand.
fn entity(text: &str) -> (String, usize) {
    let named = text[1..].split_once(';').and_then(|(name, _)| {
        let plain = ENTITIES.iter().find(|(n, _)| *n == name);
        let found = plain.map(|(_, c)| (*c).to_owned()).or_else(|| {
            let letter = name.chars().next()?;
            let accent = &name[letter.len_utf8()..];
            let (_, sign) = ENTITY_ACCENTS.iter().find(|(n, _)| *n == accent)?;
            accented(*sign, letter).map(String::from)
        })?;
        Some((found, name.len() + 2))
    });
    named.unwrap_or_else(|| ("&".to_owned(), 1))
}

/// A text as a field's value holds it, on one line.
pub(crate) fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.trim().chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' | '%' => {
                out.push('\\');
                out.push(c);
            }
            // It would start the name of a character.
            '&' if chars.peek().is_some_and(char::is_ascii_alphabetic) => out.push_str("\\&"),
            '\n' | '\r' | '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// A text between double quotes.
pub(crate) fn quoted(text: &str) -> String {
    format!("\"{}\"", encoded(text).replace('"', "\\u0022"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_have_three_ways_to_be_written() {
        assert_eq!(
            decoded(r"Caf\'e \u00e9 &eacute; \AA \cc \ss \oe"),
            "Café é é Å ç ß œ"
        );
        assert_eq!(
            decoded(r"\\ 5\% G\&T gin & tonic &copy; \uA &nope;"),
            "\\ 5% G&T gin & tonic © Ă &nope;"
        );
        assert_eq!(decoded("end\\"), "end\\");
        assert_eq!(decoded("\\é"), "é");
    }

    #[test]
    fn what_is_written_reads_back() {
        for text in [r"100% \o/ \\", "R&B &amp; Q & A", "Sí, señor", "a\\'b"] {
            assert_eq!(decoded(&encoded(text)), text);
            assert_eq!(uncommented(&encoded(text)), encoded(text));
        }
        assert_eq!(encoded(" two\nlines "), "two lines");
        assert_eq!(quoted("6\" nails"), "\"6\\u0022 nails\"");
        assert_eq!(decoded(r"6\u0022 nails"), "6\" nails");
    }

    #[test]
    fn comments_end_a_line() {
        assert_eq!(uncommented("GAB % three"), "GAB ");
        assert_eq!(uncommented(r"5\% more % no"), r"5\% more ");
        assert_eq!(uncommented("%all"), "");
    }
}
