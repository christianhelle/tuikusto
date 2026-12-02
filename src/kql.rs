//! Kusto Query Language with syntax colours, and the query under the cursor.

use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

/// Tabular operators, which follow a pipe.
pub const OPERATORS: [&str; 48] = [
    "as",
    "consume",
    "count",
    "distinct",
    "evaluate",
    "extend",
    "externaldata",
    "facet",
    "find",
    "fork",
    "getschema",
    "invoke",
    "join",
    "limit",
    "lookup",
    "make-graph",
    "make-series",
    "materialize",
    "mv-apply",
    "mv-expand",
    "order by",
    "parse",
    "parse-kv",
    "parse-where",
    "partition",
    "print",
    "project",
    "project-away",
    "project-keep",
    "project-rename",
    "project-reorder",
    "range",
    "reduce",
    "render",
    "sample",
    "sample-distinct",
    "scan",
    "search",
    "serialize",
    "sort by",
    "summarize",
    "take",
    "top",
    "top-hitters",
    "top-nested",
    "union",
    "where",
    "graph-match",
];

/// Words with a meaning of their own in KQL, besides the operators.
const KEYWORDS: [&str; 40] = [
    "let",
    "by",
    "on",
    "kind",
    "with",
    "and",
    "or",
    "not",
    "in",
    "has",
    "contains",
    "startswith",
    "endswith",
    "between",
    "asc",
    "desc",
    "nulls",
    "first",
    "last",
    "inner",
    "outer",
    "leftouter",
    "rightouter",
    "fullouter",
    "leftanti",
    "rightanti",
    "leftsemi",
    "rightsemi",
    "innerunique",
    "matches",
    "regex",
    "has_any",
    "has_all",
    "hasprefix",
    "hassuffix",
    "datatable",
    "declare",
    "query_parameters",
    "set",
    "step",
];

/// Commonly used scalar and aggregation functions, offered while typing.
pub const FUNCTIONS: [&str; 56] = [
    "ago",
    "now",
    "bin",
    "count",
    "countif",
    "dcount",
    "dcountif",
    "sum",
    "sumif",
    "avg",
    "avgif",
    "min",
    "max",
    "arg_max",
    "arg_min",
    "percentile",
    "percentiles",
    "make_list",
    "make_set",
    "make_bag",
    "any",
    "take_any",
    "iif",
    "iff",
    "case",
    "coalesce",
    "isempty",
    "isnotempty",
    "isnull",
    "isnotnull",
    "strlen",
    "strcat",
    "substring",
    "split",
    "replace_string",
    "tolower",
    "toupper",
    "trim",
    "extract",
    "parse_json",
    "todynamic",
    "tostring",
    "toint",
    "tolong",
    "todouble",
    "toreal",
    "todatetime",
    "totimespan",
    "format_datetime",
    "startofday",
    "startofweek",
    "startofmonth",
    "datetime_diff",
    "array_length",
    "bag_keys",
    "hash",
];

/// A line of KQL, with operators, keywords, literals and comments coloured.
pub fn highlight_kql(line: &str) -> Line<'static> {
    let mut spans = Vec::new();
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        let (end, colour) = if rest.starts_with("//") {
            (rest.len(), Some(Color::DarkGray))
        } else if c == '\'' || c == '"' {
            (string_end(rest, c, true), Some(Color::Green))
        } else if (c == '@' || c == 'h' || c == 'H') && rest[1..].starts_with(['\'', '"']) {
            // Verbatim strings ignore escapes, and obfuscated ones are only hidden from logs
            let quote = rest[1..].chars().next().unwrap_or('"');
            (
                1 + string_end(&rest[1..], quote, c != '@'),
                Some(Color::Green),
            )
        } else if c == '|' {
            (1, Some(Color::Cyan))
        } else if is_word(c) {
            let end = word_end(rest);
            let called = rest[end..].trim_start().starts_with('(');
            (end, word_colour(&rest[..end], called))
        } else {
            (
                rest.find(|c| is_word(c) || "'\"@|/".contains(c))
                    .unwrap_or(rest.len())
                    .max(1),
                None,
            )
        };
        let (token, after) = rest.split_at(end);
        spans.push(match colour {
            Some(colour) => Span::styled(token.to_string(), Style::new().fg(colour)),
            None => Span::raw(token.to_string()),
        });
        rest = after;
    }
    Line::from(spans)
}

pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// Where the word at the start of the text ends.
fn word_end(text: &str) -> usize {
    let end = text.find(|c| !is_word(c)).unwrap_or(text.len());
    // A dash only joins words such as `mv-expand`, not a subtraction at the end
    text[..end].trim_end_matches(['-', '.']).len().max(1)
}

/// Where the string opened by the quote at the start of the text ends,
/// after its closing quote, or at the end of the text when it is not closed.
fn string_end(text: &str, quote: char, escapes: bool) -> usize {
    let mut escaped = false;
    for (index, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' if escapes => escaped = true,
            _ if c == quote => return index + c.len_utf8(),
            _ => {}
        }
    }
    text.len()
}

/// The colour of an operator, keyword, function, literal or number, or none for a name.
fn word_colour(word: &str, called: bool) -> Option<Color> {
    let is = |names: &[&str]| names.contains(&word);
    if is(&OPERATORS) || is(&["order", "sort"]) {
        Some(Color::Blue)
    } else if is(&KEYWORDS) || is(&["true", "false", "null"]) {
        Some(Color::Magenta)
    } else if word.starts_with(|c: char| c.is_ascii_digit()) {
        Some(Color::Yellow)
    } else if called {
        Some(Color::LightBlue)
    } else {
        None
    }
}

/// The lines of the query at a line, as the first and last line, like Kusto.Explorer:
/// queries are told apart by the blank lines between them.
/// Returns `None` on a blank line.
pub fn block_at(lines: &[String], row: usize) -> Option<(usize, usize)> {
    let blank = |row: usize| lines[row].trim().is_empty();
    if row >= lines.len() || blank(row) {
        return None;
    }
    let first = (0..row).rev().find(|&r| blank(r)).map_or(0, |r| r + 1);
    let last = (row + 1..lines.len())
        .find(|&r| blank(r))
        .map_or(lines.len() - 1, |r| r - 1);
    Some((first, last))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coloured(line: &str) -> Vec<(String, Option<Color>)> {
        highlight_kql(line)
            .spans
            .into_iter()
            .map(|span| (span.content.into_owned(), span.style.fg))
            .collect()
    }

    fn colour_of(line: &str, token: &str) -> Option<Color> {
        coloured(line)
            .into_iter()
            .find(|(text, _)| text == token)
            .unwrap_or_else(|| panic!("no {token} in {line}"))
            .1
    }

    #[test]
    fn keeps_the_text() {
        let line = "StormEvents | where State == 'TEXAS' // big";
        let text: String = coloured(line).into_iter().map(|(t, _)| t).collect();
        assert_eq!(text, line);
    }

    #[test]
    fn colours_operators_pipes_and_keywords() {
        let line = "T | mv-expand x | summarize count() by State";
        assert_eq!(colour_of(line, "|"), Some(Color::Cyan));
        assert_eq!(colour_of(line, "mv-expand"), Some(Color::Blue));
        assert_eq!(colour_of(line, "summarize"), Some(Color::Blue));
        assert_eq!(colour_of(line, "by"), Some(Color::Magenta));
        assert_eq!(colour_of(line, "count"), Some(Color::Blue));
        assert_eq!(colour_of(line, "State"), None);
    }

    #[test]
    fn colours_functions_strings_numbers_and_comments() {
        let line = r#"T | where Time > ago(1d) and Name == "a \" b" // note"#;
        assert_eq!(colour_of(line, "ago"), Some(Color::LightBlue));
        assert_eq!(colour_of(line, "1d"), Some(Color::Yellow));
        assert_eq!(colour_of(line, r#""a \" b""#), Some(Color::Green));
        assert_eq!(colour_of(line, "// note"), Some(Color::DarkGray));
    }

    #[test]
    fn colours_verbatim_strings() {
        let line = r#"print @"C:\temp""#;
        assert_eq!(colour_of(line, r#"@"C:\temp""#), Some(Color::Green));
    }

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(String::from).collect()
    }

    #[test]
    fn finds_the_query_between_blank_lines() {
        let text = lines("A\n| take 1\n\nB\n| count\n| take 2\n\n\nC");
        assert_eq!(block_at(&text, 0), Some((0, 1)));
        assert_eq!(block_at(&text, 1), Some((0, 1)));
        assert_eq!(block_at(&text, 4), Some((3, 5)));
        assert_eq!(block_at(&text, 8), Some((8, 8)));
        assert_eq!(block_at(&text, 2), None);
    }

    #[test]
    fn a_line_of_spaces_separates_queries() {
        let text = lines("A\n   \nB");
        assert_eq!(block_at(&text, 2), Some((2, 2)));
    }
}
