//! A table of results with a selected cell, scrolled both ways.

use serde_json::Value;

use crate::kusto::DataTable;

/// The narrowest and widest a column is drawn.
const MIN_WIDTH: usize = 4;
const MAX_WIDTH: usize = 40;
/// How many rows are measured to size the columns.
const MEASURED_ROWS: usize = 500;

/// The text of a cell as the grid shows it, on one line.
pub fn cell_text(value: &Value) -> String {
    let text = match value {
        Value::Null => String::new(),
        Value::String(text) => datetime_text(text).unwrap_or_else(|| text.clone()),
        other => other.to_string(),
    };
    text.replace(['\r', '\n', '\t'], " ")
}

/// `2026-01-01T00:00:00Z` as `2026-01-01 00:00:00`, like Kusto.Explorer.
fn datetime_text(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let looks_like_datetime = text.len() >= 20
        && text.ends_with('Z')
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':';
    looks_like_datetime.then(|| text[..text.len() - 1].replacen('T', " ", 1))
}

/// The text of a cell spelled out in full, such as a `dynamic` value as indented JSON.
pub fn cell_detail(value: &Value) -> String {
    match value {
        Value::String(text) => match serde_json::from_str::<Value>(text) {
            // Dynamic values sometimes arrive as JSON in a string
            Ok(json @ (Value::Object(_) | Value::Array(_))) => pretty(&json),
            _ => text.clone(),
        },
        Value::Null => String::new(),
        other => pretty(other),
    }
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

/// A row as one JSON object, its columns as the keys.
pub fn row_json(table: &DataTable, row: usize) -> Value {
    let mut object = serde_json::Map::new();
    if let Some(values) = table.rows.get(row) {
        for (column, value) in table.columns.iter().zip(values) {
            object.insert(column.name.clone(), value.clone());
        }
    }
    Value::Object(object)
}

/// How wide each column of the table is drawn, to fit its name and values.
pub fn column_widths(table: &DataTable) -> Vec<usize> {
    table
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let widest = table
                .rows
                .iter()
                .take(MEASURED_ROWS)
                .filter_map(|row| row.get(index))
                .map(|value| cell_text(value).chars().count())
                .max()
                .unwrap_or(0);
            widest
                .max(column.name.chars().count())
                .clamp(MIN_WIDTH, MAX_WIDTH)
        })
        .collect()
}

/// How many columns from the first one fit in the width, with a space between
/// them, and always at least one.
pub fn columns_that_fit(widths: &[usize], first: usize, width: usize) -> usize {
    let mut used = 0;
    let mut count = 0;
    for column_width in widths.iter().skip(first) {
        used += column_width + usize::from(count > 0);
        if used > width && count > 0 {
            break;
        }
        count += 1;
    }
    count
}

/// The selected cell and how far the grid is scrolled.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Grid {
    pub row: usize,
    pub column: usize,
    /// The first row shown.
    pub top: usize,
    /// The first column shown.
    pub left: usize,
}

impl Grid {
    /// Moves the selection by rows, staying within the rows there are.
    pub fn move_rows(&mut self, by: isize, rows: usize) {
        self.row = self
            .row
            .saturating_add_signed(by)
            .min(rows.saturating_sub(1));
    }

    /// Moves the selection by columns, staying within the columns there are.
    pub fn move_columns(&mut self, by: isize, columns: usize) {
        self.column = self
            .column
            .saturating_add_signed(by)
            .min(columns.saturating_sub(1));
    }

    /// Scrolls so the selected cell shows, in a grid this many rows high and
    /// characters wide.
    pub fn follow(&mut self, height: usize, widths: &[usize], width: usize) {
        let height = height.max(1);
        if self.row < self.top {
            self.top = self.row;
        } else if self.row >= self.top + height {
            self.top = self.row + 1 - height;
        }
        if self.column < self.left {
            self.left = self.column;
        }
        while self.left < self.column
            && self.column >= self.left + columns_that_fit(widths, self.left, width)
        {
            self.left += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kusto::Column;
    use serde_json::json;

    fn table(columns: &[&str], rows: Vec<Vec<Value>>) -> DataTable {
        DataTable {
            name: "PrimaryResult".into(),
            columns: columns
                .iter()
                .map(|name| Column {
                    name: name.to_string(),
                    kind: "string".into(),
                })
                .collect(),
            rows,
        }
    }

    #[test]
    fn shows_cells_on_one_line() {
        assert_eq!(cell_text(&json!("a\nb")), "a b");
        assert_eq!(cell_text(&Value::Null), "");
        assert_eq!(cell_text(&json!(1.5)), "1.5");
        assert_eq!(cell_text(&json!(true)), "true");
        assert_eq!(cell_text(&json!({"k": [1, 2]})), r#"{"k":[1,2]}"#);
    }

    #[test]
    fn shows_datetimes_without_the_t_and_z() {
        assert_eq!(
            cell_text(&json!("2026-01-01T10:20:30.1234567Z")),
            "2026-01-01 10:20:30.1234567"
        );
        assert_eq!(cell_text(&json!("not-a-dateTime-Z")), "not-a-dateTime-Z");
    }

    #[test]
    fn spells_out_dynamic_values() {
        assert_eq!(cell_detail(&json!({"k": 1})), "{\n  \"k\": 1\n}");
        assert_eq!(cell_detail(&json!("[1]")), "[\n  1\n]");
        assert_eq!(cell_detail(&json!("plain")), "plain");
    }

    #[test]
    fn makes_an_object_of_a_row() {
        let table = table(&["a", "b"], vec![vec![json!(1), json!("x")]]);
        assert_eq!(row_json(&table, 0), json!({"a": 1, "b": "x"}));
    }

    #[test]
    fn sizes_columns_to_fit_names_and_values() {
        let long = "x".repeat(100);
        let table = table(
            &["id", "name", "description"],
            vec![vec![json!(1), json!("Alexander"), json!(long)]],
        );

        assert_eq!(column_widths(&table), vec![4, 9, 40]);
    }

    #[test]
    fn counts_the_columns_that_fit() {
        let widths = [10, 10, 10];
        assert_eq!(columns_that_fit(&widths, 0, 21), 2);
        assert_eq!(columns_that_fit(&widths, 0, 20), 1);
        assert_eq!(columns_that_fit(&widths, 2, 100), 1);
        assert_eq!(columns_that_fit(&widths, 0, 3), 1);
    }

    #[test]
    fn moves_within_the_table() {
        let mut grid = Grid::default();
        grid.move_rows(5, 3);
        assert_eq!(grid.row, 2);
        grid.move_rows(-10, 3);
        assert_eq!(grid.row, 0);
        grid.move_columns(1, 2);
        grid.move_columns(1, 2);
        assert_eq!(grid.column, 1);
    }

    #[test]
    fn scrolls_to_show_the_selection() {
        let widths = [10, 10, 10, 10];
        let mut grid = Grid {
            row: 12,
            column: 3,
            ..Grid::default()
        };

        grid.follow(5, &widths, 21);

        assert_eq!(grid.top, 8);
        assert_eq!(grid.left, 2);

        grid.row = 0;
        grid.column = 0;
        grid.follow(5, &widths, 21);
        assert_eq!((grid.top, grid.left), (0, 0));
    }
}
