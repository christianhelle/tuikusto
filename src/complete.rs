//! What to offer while typing a query: operators, tables, columns and functions.

use crate::kql::{FUNCTIONS, OPERATORS};
use crate::schema::Schema;

/// How many suggestions are offered at most.
const LIMIT: usize = 50;

/// Words that fit where the cursor is, and the start of the word they replace.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Suggestions {
    /// The part of the word typed before the cursor.
    pub prefix: String,
    pub items: Vec<String>,
}

fn is_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

/// Suggests words for the cursor, given the query up to the cursor, the whole
/// query and the schema of its database.
pub fn suggest(before: &str, query: &str, schema: Option<&Schema>) -> Suggestions {
    let start = before
        .char_indices()
        .rev()
        .take_while(|&(_, c)| is_name(c))
        .last()
        .map_or(before.len(), |(index, _)| index);
    let prefix = &before[start..];
    let rest = before[..start].trim_end();
    let last_word = rest
        .rsplit(|c: char| !is_name(c))
        .next()
        .unwrap_or_default();
    let mut words: Vec<String> = Vec::new();
    if rest.ends_with('|') {
        words.extend(OPERATORS.iter().map(|op| op.to_string()));
    } else if rest.is_empty()
        || rest.ends_with(';')
        || rest.ends_with('(') && last_word.is_empty()
        || ["join", "union", "lookup", "in"].contains(&last_word)
    {
        words.extend(entities(schema));
        words.push("let".into());
    } else {
        words.extend(columns_in(query, schema));
        words.extend(FUNCTIONS.iter().map(|f| f.to_string()));
        words.extend(entities(schema));
    }
    Suggestions {
        prefix: prefix.to_string(),
        items: matching(words, prefix),
    }
}

/// The names of the tables, views, external tables and functions of the schema.
fn entities(schema: Option<&Schema>) -> Vec<String> {
    let Some(schema) = schema else {
        return Vec::new();
    };
    schema
        .tables
        .iter()
        .chain(&schema.materialized_views)
        .chain(&schema.external_tables)
        .map(|entity| entity.name.clone())
        .chain(schema.functions.iter().map(|f| f.name.clone()))
        .collect()
}

/// The columns of the tables the query names.
fn columns_in(query: &str, schema: Option<&Schema>) -> Vec<String> {
    let Some(schema) = schema else {
        return Vec::new();
    };
    query
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter_map(|word| schema.columns_of(word))
        .flatten()
        .map(|column| column.name.clone())
        .collect()
}

/// The words that start with the prefix, then those that contain it, without repeats.
fn matching(words: Vec<String>, prefix: &str) -> Vec<String> {
    let prefix = prefix.to_lowercase();
    let mut starting = Vec::new();
    let mut containing = Vec::new();
    for word in words {
        let lower = word.to_lowercase();
        if starting.contains(&word) || containing.contains(&word) {
            continue;
        }
        if lower.starts_with(&prefix) {
            starting.push(word);
        } else if lower.contains(&prefix) {
            containing.push(word);
        }
    }
    starting.extend(containing);
    starting.truncate(LIMIT);
    starting
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kusto::Column;
    use crate::schema::{Entity, Function};

    fn schema() -> Schema {
        let column = |name: &str| Column {
            name: name.into(),
            kind: "string".into(),
        };
        Schema {
            tables: vec![
                Entity {
                    name: "StormEvents".into(),
                    columns: vec![column("State"), column("EventType")],
                },
                Entity {
                    name: "PopulationData".into(),
                    columns: vec![column("Population")],
                },
            ],
            functions: vec![Function {
                name: "StormsIn".into(),
                parameters: "(state:string)".into(),
                body: String::new(),
            }],
            ..Schema::default()
        }
    }

    #[test]
    fn offers_operators_after_a_pipe() {
        let s = suggest("StormEvents | su", "StormEvents | su", Some(&schema()));
        assert_eq!(s.prefix, "su");
        assert_eq!(s.items[0], "summarize");

        let s = suggest("T\n| ", "T\n| ", None);
        assert!(s.items.contains(&"where".to_string()));
    }

    #[test]
    fn operators_with_a_dash_match_as_typed() {
        let s = suggest("T | mv-", "T | mv-", None);
        assert_eq!(s.prefix, "mv-");
        assert_eq!(s.items, vec!["mv-apply", "mv-expand"]);
    }

    #[test]
    fn offers_tables_and_functions_at_the_start() {
        let s = suggest("Sto", "Sto", Some(&schema()));
        assert_eq!(s.items, vec!["StormEvents", "StormsIn"]);
    }

    #[test]
    fn offers_tables_after_join() {
        let s = suggest("StormEvents | join kind=inner Pop", "", Some(&schema()));
        assert_eq!(s.items, vec!["PopulationData"]);
    }

    #[test]
    fn offers_columns_of_the_tables_in_the_query() {
        let query = "StormEvents | where St";
        let s = suggest(query, query, Some(&schema()));
        assert_eq!(s.items[0], "State");
        assert!(!s.items.contains(&"Population".to_string()));
    }

    #[test]
    fn offers_functions_too() {
        let query = "StormEvents | where Time > ag";
        let s = suggest(query, query, Some(&schema()));
        assert!(s.items.contains(&"ago".to_string()));
    }

    #[test]
    fn words_containing_the_prefix_come_after_those_starting_with_it() {
        let query = "StormEvents | project type";
        let s = suggest(query, query, Some(&schema()));
        assert_eq!(s.items[0], "EventType");
    }
}
