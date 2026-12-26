// Ported from Exiled Exchange 2 renderer/src/parser/Parser.ts (itemTextToSections) @ a025aebe (MIT).
//! Item text split into its sections, the blocks between `--------` lines.

use super::ParseError;

/// Real items are far below these; text past them is not an item.
pub const MAX_BYTES: usize = 32 * 1024;
pub const MAX_LINES: usize = 400;

/// Gem icons in copied text.
const ZWSP: char = '\u{200b}';

/// The text without zero-width spaces, checked against the limits.
pub fn clean(text: &str) -> Result<String, ParseError> {
    // Bytes first: counting the lines of a huge text is wasted work.
    let lines = if text.len() > MAX_BYTES {
        None
    } else {
        Some(text.lines().count())
    };
    if lines.is_none_or(|lines| lines > MAX_LINES) {
        return Err(ParseError::TooLarge {
            bytes: text.len(),
            lines,
        });
    }
    Ok(text.replace(ZWSP, ""))
}

/// Non-empty sections of `text`, as lines.
pub fn split(text: &str) -> Vec<Vec<&str>> {
    text.lines()
        .collect::<Vec<_>>()
        .split(|line| *line == "--------")
        .filter(|section| !section.is_empty())
        .map(<[&str]>::to_vec)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // From EE2 specs/Parser/parsers.test.ts: "empty string should not throw".
    #[test]
    fn empty_text_has_no_sections() {
        assert!(split("").is_empty());
    }

    #[test]
    fn windows_line_ends_split_too() {
        assert_eq!(
            split("a\r\nb\r\n--------\r\nc\r\n"),
            [vec!["a", "b"], vec!["c"]]
        );
    }

    #[test]
    fn text_over_the_limits_is_refused() {
        assert!(matches!(
            clean(&"a\n".repeat(MAX_LINES + 1)),
            Err(ParseError::TooLarge { .. })
        ));
        assert!(matches!(
            clean(&"a".repeat(MAX_BYTES + 1)),
            Err(ParseError::TooLarge { .. })
        ));
        assert_eq!(clean("gem\u{200b}").unwrap(), "gem");
    }
}
