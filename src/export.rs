//! Results as text for other programs: CSV, tab separated values and JSON.

use serde_json::Value;

use crate::grid::row_json;
use crate::kusto::DataTable;

/// A value as plain text, strings without their quotes and null as nothing.
fn plain(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The table as CSV with a header row, quoting fields as RFC 4180 does.
pub fn to_csv(table: &DataTable) -> String {
    let field = |text: String| {
        if text.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", text.replace('"', "\"\""))
        } else {
            text
        }
    };
    let header = table.columns.iter().map(|c| field(c.name.clone()));
    let mut lines = vec![header.collect::<Vec<_>>().join(",")];
    lines.extend(table.rows.iter().map(|row| {
        row.iter()
            .map(|v| field(plain(v)))
            .collect::<Vec<_>>()
            .join(",")
    }));
    lines.join("\r\n") + "\r\n"
}

/// The table as tab separated values with a header row, to paste into a spreadsheet.
pub fn to_tsv(table: &DataTable) -> String {
    let field = |text: String| text.replace(['\t', '\r', '\n'], " ");
    let header = table.columns.iter().map(|c| field(c.name.clone()));
    let mut lines = vec![header.collect::<Vec<_>>().join("\t")];
    lines.extend(table.rows.iter().map(|row| {
        row.iter()
            .map(|v| field(plain(v)))
            .collect::<Vec<_>>()
            .join("\t")
    }));
    lines.join("\n")
}

/// The table as a JSON array with an object for each row.
pub fn to_json(table: &DataTable) -> String {
    let rows: Vec<Value> = (0..table.rows.len())
        .map(|row| row_json(table, row))
        .collect();
    serde_json::to_string_pretty(&rows).unwrap_or_default()
}

/// The table in the format the file name asks for: JSON for `.json`, or else CSV.
pub fn for_file(table: &DataTable, path: &str) -> String {
    if path.to_lowercase().ends_with(".json") {
        to_json(table)
    } else {
        to_csv(table)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kusto::Column;
    use serde_json::json;

    fn table() -> DataTable {
        DataTable {
            name: "PrimaryResult".into(),
            columns: ["name", "count", "tags"]
                .iter()
                .map(|name| Column {
                    name: name.to_string(),
                    kind: "string".into(),
                })
                .collect(),
            rows: vec![
                vec![json!("Smith, \"J\""), json!(2), json!(["a"])],
                vec![json!("plain"), Value::Null, json!({"k": "v"})],
            ],
        }
    }

    #[test]
    fn writes_csv() {
        assert_eq!(
            to_csv(&table()),
            "name,count,tags\r\n\"Smith, \"\"J\"\"\",2,\"[\"\"a\"\"]\"\r\nplain,,\"{\"\"k\"\":\"\"v\"\"}\"\r\n"
        );
    }

    #[test]
    fn writes_tab_separated_values() {
        assert_eq!(
            to_tsv(&table()),
            "name\tcount\ttags\nSmith, \"J\"\t2\t[\"a\"]\nplain\t\t{\"k\":\"v\"}"
        );
    }

    #[test]
    fn writes_json_objects() {
        let json: Value = serde_json::from_str(&to_json(&table())).unwrap();
        assert_eq!(
            json[1],
            json!({"name": "plain", "count": null, "tags": {"k": "v"}})
        );
    }

    #[test]
    fn picks_the_format_by_extension() {
        assert!(for_file(&table(), "out.JSON").starts_with('['));
        assert!(for_file(&table(), "out.csv").starts_with("name,"));
    }
}
