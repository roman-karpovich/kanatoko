//! The text layout of written fixtures.

/// Prettier's default `printWidth`.
const WIDTH: usize = 80;

/// Turns pretty-printed `serde_json` output into the layout that Prettier's
/// defaults give it, so that format checks in host repositories accept it.
///
/// The two agree except for the final newline and for arrays of plain values,
/// which Prettier puts on one line if they fit. A capture bundle has no other
/// case where they could differ: its nested arrays are always inside objects,
/// and it has no long arrays of numbers.
pub(crate) fn format(pretty: &str) -> String {
    let mut output = String::with_capacity(pretty.len() + 1);
    let mut lines = pretty.lines();
    while let Some(line) = lines.next() {
        // JSON escapes line breaks and closes strings with a quote, so a line
        // ending in a bracket always opens an array.
        let collapsed = line
            .ends_with('[')
            .then(|| collapse(line, lines.clone()))
            .flatten();
        if let Some((text, consumed)) = collapsed {
            output.push_str(&text);
            lines.nth(consumed - 1);
        } else {
            output.push_str(line);
        }
        output.push('\n');
    }
    output
}

/// Joins an array of plain values into one line and returns it with the number
/// of joined lines after `open`, or `None` if the array has to stay expanded.
fn collapse<'a>(open: &str, rest: impl Iterator<Item = &'a str>) -> Option<(String, usize)> {
    let mut joined = open.to_owned();
    for (index, line) in rest.enumerate() {
        let value = line.trim_start();
        let closes = value.starts_with(']');
        if !closes && value.ends_with(['{', '[']) {
            return None;
        }
        if !closes && index > 0 {
            joined.push(' ');
        }
        joined.push_str(value);
        if joined.chars().count() > WIDTH {
            return None;
        }
        if closes {
            return Some((joined, index + 1));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::format;

    fn formatted(value: &serde_json::Value) -> String {
        format(&serde_json::to_string_pretty(value).unwrap())
    }

    /// The expected text is the output of Prettier 3.10.3 for the same value.
    #[test]
    fn matches_prettier() {
        let value = json!({
            "a_fits_80": ["x".repeat(60)],
            "b_needs_81": ["x".repeat(60)],
            "empty": [],
            "last": ["ends with [", "]", "a\nb"],
            "mixed": [null, { "vec": ["void", true, 7] }, { "map": {} }],
            "z": ["x".repeat(40), "y".repeat(40)],
        });
        let expected = include_str!("../tests/data/prettier.json");
        assert_eq!(formatted(&value), expected);
    }

    #[test]
    fn keeps_the_value() {
        let value = json!({ "a": [1, 2], "b": [["c"], []], "d": [{ "e": [null] }] });
        let text = formatted(&value);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text).unwrap(),
            value
        );
    }
}
