//! Built-in sample clusters and data, for `kusto --demo`.

use std::cmp::Ordering;
use std::time::Duration;

use anyhow::{Context, bail};
use serde_json::{Map, Value, json};

use crate::kusto::{Column, DataPlane, DataTable, QueryResponse, QueryStats, is_command};
use crate::management::{Cluster, Management};
use crate::state::{AppState, Effect};

/// The demo cluster's name and address.
pub const CLUSTER: &str = "help";
pub const URI: &str = "https://help.kusto.windows.net";

/// The databases the demo cluster holds.
pub const SAMPLES: &str = "Samples";
pub const SALES: &str = "ContosoSales";

/// Resource Manager listing the demo cluster.
pub struct DemoManagement;

impl Management for DemoManagement {
    async fn list_clusters(&self, _subscription: Option<&str>) -> anyhow::Result<Vec<Cluster>> {
        Ok(vec![Cluster {
            name: CLUSTER.into(),
            subscription_id: "demo".into(),
            resource_group: "demo".into(),
            location: "westeurope".into(),
            uri: URI.into(),
        }])
    }
}

/// The demo cluster answering queries with sample data.
pub struct DemoData;

impl DataPlane for DemoData {
    async fn execute(
        &self,
        _cluster: &str,
        database: &str,
        text: &str,
    ) -> anyhow::Result<QueryResponse> {
        answer(database, text)
    }
}

/// The app as the demo starts: the sample cluster opening `Samples`, with a
/// query ready to run.
pub fn start() -> (AppState, Vec<Effect>) {
    let (mut state, effects) = AppState::with_clusters(None);
    state.reopen = vec![(URI.into(), SAMPLES.into())];
    if let Some(tab) = state.tabs.first_mut() {
        tab.cluster = Some(URI.into());
        tab.cluster_name = CLUSTER.into();
        tab.database = Some(SAMPLES.into());
        tab.editor
            .set_text("StormEvents\n| where State == \"Texas\"\n| take 10");
    }
    (state, effects)
}

/// A sample table or materialized view.
struct TableSpec {
    name: &'static str,
    materialized: bool,
    columns: &'static [(&'static str, &'static str)],
    rows: fn() -> Vec<Vec<Value>>,
}

impl TableSpec {
    fn data(&self) -> DataTable {
        DataTable {
            name: self.name.into(),
            columns: self
                .columns
                .iter()
                .map(|(name, kind)| Column {
                    name: (*name).into(),
                    kind: (*kind).into(),
                })
                .collect(),
            rows: (self.rows)(),
        }
    }

    fn schema(&self) -> Value {
        json!({
            "Name": self.name,
            "OrderedColumns": self
                .columns
                .iter()
                .map(|(name, kind)| json!({ "Name": name, "CslType": kind }))
                .collect::<Vec<_>>(),
        })
    }
}

/// A sample stored function.
struct FunctionSpec {
    name: &'static str,
    parameter: &'static str,
    body: &'static str,
}

impl FunctionSpec {
    fn schema(&self) -> Value {
        let parameters = match self.parameter.is_empty() {
            true => Vec::new(),
            false => vec![json!({ "Name": self.parameter, "CslType": "string" })],
        };
        json!({ "Name": self.name, "InputParameters": parameters, "Body": self.body })
    }
}

const STORM_EVENTS_COLUMNS: &[(&str, &str)] = &[
    ("StartTime", "datetime"),
    ("EndTime", "datetime"),
    ("State", "string"),
    ("EventType", "string"),
    ("InjuriesDirect", "long"),
    ("DeathsDirect", "long"),
    ("DamageProperty", "long"),
];

fn storm_events() -> Vec<Vec<Value>> {
    vec![
        storm(
            "2024-01-02T10:15:00Z",
            "2024-01-02T10:45:00Z",
            "Texas",
            "Thunderstorm Wind",
            2,
            0,
            15000,
        ),
        storm(
            "2024-01-02T11:20:00Z",
            "2024-01-02T12:10:00Z",
            "Texas",
            "Flash Flood",
            0,
            1,
            85000,
        ),
        storm(
            "2024-01-05T08:05:00Z",
            "2024-01-05T08:35:00Z",
            "California",
            "Hail",
            1,
            0,
            12000,
        ),
        storm(
            "2024-01-05T14:30:00Z",
            "2024-01-05T15:00:00Z",
            "California",
            "Wildfire",
            3,
            0,
            250000,
        ),
        storm(
            "2024-02-01T16:45:00Z",
            "2024-02-01T17:30:00Z",
            "Florida",
            "Tornado",
            5,
            2,
            480000,
        ),
        storm(
            "2024-02-01T18:00:00Z",
            "2024-02-01T19:15:00Z",
            "Florida",
            "Flash Flood",
            0,
            0,
            95000,
        ),
        storm(
            "2024-02-14T09:10:00Z",
            "2024-02-14T09:40:00Z",
            "New York",
            "Winter Storm",
            1,
            0,
            22000,
        ),
        storm(
            "2024-02-14T13:25:00Z",
            "2024-02-14T14:05:00Z",
            "New York",
            "Heavy Snow",
            0,
            1,
            40000,
        ),
        storm(
            "2024-03-03T12:00:00Z",
            "2024-03-03T12:30:00Z",
            "Illinois",
            "Thunderstorm Wind",
            0,
            0,
            8000,
        ),
        storm(
            "2024-03-03T15:45:00Z",
            "2024-03-03T16:20:00Z",
            "Illinois",
            "Tornado",
            4,
            1,
            320000,
        ),
        storm(
            "2024-03-18T07:30:00Z",
            "2024-03-18T08:00:00Z",
            "Texas",
            "Hail",
            0,
            0,
            6000,
        ),
        storm(
            "2024-03-18T19:05:00Z",
            "2024-03-18T19:45:00Z",
            "Texas",
            "Thunderstorm Wind",
            1,
            0,
            18000,
        ),
        storm(
            "2024-04-02T10:00:00Z",
            "2024-04-02T11:00:00Z",
            "California",
            "Wildfire",
            2,
            0,
            410000,
        ),
        storm(
            "2024-04-02T14:15:00Z",
            "2024-04-02T14:45:00Z",
            "Arizona",
            "Heat",
            6,
            3,
            0,
        ),
        storm(
            "2024-04-20T08:40:00Z",
            "2024-04-20T09:20:00Z",
            "Florida",
            "Tornado",
            3,
            0,
            275000,
        ),
        storm(
            "2024-04-20T17:10:00Z",
            "2024-04-20T17:50:00Z",
            "Louisiana",
            "Flash Flood",
            0,
            1,
            120000,
        ),
    ]
}

const POPULATION_COLUMNS: &[(&str, &str)] = &[
    ("State", "string"),
    ("Population", "long"),
    ("Year", "long"),
];

fn population() -> Vec<Vec<Value>> {
    vec![
        population_row("Texas", 30503301, 2023),
        population_row("California", 38965193, 2023),
        population_row("Florida", 22610726, 2023),
        population_row("New York", 19571216, 2023),
        population_row("Illinois", 12549689, 2023),
        population_row("Arizona", 7431344, 2023),
        population_row("Louisiana", 4573749, 2023),
        population_row("Washington", 7812880, 2023),
    ]
}

const DAILY_STORMS_COLUMNS: &[(&str, &str)] = &[
    ("Day", "datetime"),
    ("Storms", "long"),
    ("Injuries", "long"),
];

fn daily_storms() -> Vec<Vec<Value>> {
    vec![
        daily("2024-01-02T00:00:00Z", 2, 2),
        daily("2024-01-05T00:00:00Z", 2, 4),
        daily("2024-02-01T00:00:00Z", 2, 5),
        daily("2024-02-14T00:00:00Z", 2, 1),
        daily("2024-03-03T00:00:00Z", 2, 4),
        daily("2024-03-18T00:00:00Z", 2, 1),
        daily("2024-04-02T00:00:00Z", 2, 8),
        daily("2024-04-20T00:00:00Z", 2, 3),
    ]
}

const SALES_COLUMNS: &[(&str, &str)] = &[
    ("OrderDate", "datetime"),
    ("Product", "string"),
    ("Region", "string"),
    ("Quantity", "long"),
    ("Revenue", "real"),
];

fn sales() -> Vec<Vec<Value>> {
    vec![
        sale(
            "2024-01-03T00:00:00Z",
            "Espresso Machine",
            "North",
            "3",
            1197.0,
        ),
        sale("2024-01-03T00:00:00Z", "Coffee Beans", "North", "40", 640.0),
        sale(
            "2024-01-10T00:00:00Z",
            "Espresso Machine",
            "South",
            "2",
            798.0,
        ),
        sale("2024-01-10T00:00:00Z", "Grinder", "South", "5", 445.0),
        sale("2024-01-18T00:00:00Z", "Coffee Beans", "West", "60", 960.0),
        sale("2024-01-18T00:00:00Z", "Kettle", "West", "12", 540.0),
        sale(
            "2024-02-02T00:00:00Z",
            "Espresso Machine",
            "East",
            "4",
            1596.0,
        ),
        sale("2024-02-02T00:00:00Z", "Grinder", "East", "6", 534.0),
        sale(
            "2024-02-14T00:00:00Z",
            "Coffee Beans",
            "North",
            "80",
            1280.0,
        ),
        sale("2024-02-14T00:00:00Z", "Kettle", "North", "15", 675.0),
        sale(
            "2024-03-01T00:00:00Z",
            "Espresso Machine",
            "West",
            "5",
            1995.0,
        ),
        sale("2024-03-01T00:00:00Z", "Grinder", "West", "8", 712.0),
        sale("2024-03-12T00:00:00Z", "Coffee Beans", "South", "45", 720.0),
        sale("2024-03-12T00:00:00Z", "Kettle", "South", "10", 450.0),
        sale(
            "2024-04-05T00:00:00Z",
            "Espresso Machine",
            "East",
            "3",
            1197.0,
        ),
        sale("2024-04-05T00:00:00Z", "Coffee Beans", "East", "70", 1120.0),
    ]
}

const PRODUCTS_COLUMNS: &[(&str, &str)] = &[
    ("Name", "string"),
    ("Category", "string"),
    ("Price", "real"),
];

fn products() -> Vec<Vec<Value>> {
    vec![
        product("Espresso Machine", "Machines", 399.0),
        product("Grinder", "Machines", 89.0),
        product("Coffee Beans", "Consumables", 16.0),
        product("Kettle", "Machines", 45.0),
        product("French Press", "Brewers", 35.0),
        product("Filter", "Consumables", 8.0),
        product("Scale", "Accessories", 29.0),
        product("Mug", "Accessories", 12.0),
    ]
}

const SAMPLES_TABLES: &[TableSpec] = &[
    TableSpec {
        name: "StormEvents",
        materialized: false,
        columns: STORM_EVENTS_COLUMNS,
        rows: storm_events,
    },
    TableSpec {
        name: "PopulationData",
        materialized: false,
        columns: POPULATION_COLUMNS,
        rows: population,
    },
    TableSpec {
        name: "DailyStorms",
        materialized: true,
        columns: DAILY_STORMS_COLUMNS,
        rows: daily_storms,
    },
];

const SALES_TABLES: &[TableSpec] = &[
    TableSpec {
        name: "Sales",
        materialized: false,
        columns: SALES_COLUMNS,
        rows: sales,
    },
    TableSpec {
        name: "Products",
        materialized: false,
        columns: PRODUCTS_COLUMNS,
        rows: products,
    },
];

const SAMPLES_FUNCTIONS: &[FunctionSpec] = &[FunctionSpec {
    name: "StormsIn",
    parameter: "state",
    body: "{ StormEvents | where State == state }",
}];

const SALES_FUNCTIONS: &[FunctionSpec] = &[FunctionSpec {
    name: "RevenueByRegion",
    parameter: "",
    body: "{ Sales | summarize sum(Revenue) by Region }",
}];

fn specs(database: &str) -> &'static [TableSpec] {
    if database.eq_ignore_ascii_case(SAMPLES) {
        SAMPLES_TABLES
    } else if database.eq_ignore_ascii_case(SALES) {
        SALES_TABLES
    } else {
        &[]
    }
}

fn functions(database: &str) -> &'static [FunctionSpec] {
    if database.eq_ignore_ascii_case(SAMPLES) {
        SAMPLES_FUNCTIONS
    } else if database.eq_ignore_ascii_case(SALES) {
        SALES_FUNCTIONS
    } else {
        &[]
    }
}

fn databases() -> [&'static str; 2] {
    [SAMPLES, SALES]
}

fn answer(database: &str, text: &str) -> anyhow::Result<QueryResponse> {
    match is_command(text) {
        true => command(database, text),
        false => query(database, text),
    }
}

fn command(database: &str, text: &str) -> anyhow::Result<QueryResponse> {
    let lowered = text.trim().to_ascii_lowercase();
    if lowered.starts_with(".show databases") {
        let table = DataTable {
            name: "Databases".into(),
            columns: vec![column("DatabaseName", "string")],
            rows: databases()
                .into_iter()
                .map(|name| vec![json!(name)])
                .collect(),
        };
        return Ok(response(vec![table], 0));
    }
    if lowered.starts_with(".show tables") {
        let rows = specs(database)
            .iter()
            .filter(|spec| !spec.materialized)
            .map(|spec| vec![json!(spec.name), json!(database)])
            .collect();
        let table = DataTable {
            name: "Tables".into(),
            columns: vec![
                column("TableName", "string"),
                column("DatabaseName", "string"),
            ],
            rows,
        };
        return Ok(response(vec![table], 0));
    }
    let schema = (lowered.starts_with(".show database") && lowered.contains("schema"))
        || lowered.starts_with(".show schema");
    if schema {
        let name = schema_database(text).unwrap_or(database);
        let table = DataTable {
            name: "DatabaseSchema".into(),
            columns: vec![column("DatabaseSchema", "string")],
            rows: vec![vec![json!(schema_json(name).to_string())]],
        };
        return Ok(response(vec![table], 0));
    }
    bail!("demo: only .show databases, .show tables and .show database ... schema are available")
}

/// The database named in `.show database ['X'] schema as json`.
fn schema_database(text: &str) -> Option<&str> {
    let start = text
        .find("['")
        .map(|index| index + 2)
        .or_else(|| text.find("[\"").map(|index| index + 2))?;
    let rest = &text[start..];
    let end = rest.find("']").or_else(|| rest.find("\"]"))?;
    Some(&rest[..end])
}

fn query(database: &str, text: &str) -> anyhow::Result<QueryResponse> {
    let (table, scanned) = run(database, text, 0)?;
    Ok(response(vec![table], scanned))
}

fn run(database: &str, text: &str, depth: usize) -> anyhow::Result<(DataTable, usize)> {
    let pipeline = pipeline(text);
    let source = pipeline
        .first()
        .context("demo: write a query such as StormEvents | take 10")?;
    let (mut table, scanned) = source_table(database, source, depth)?;
    for operation in pipeline.iter().skip(1) {
        apply(&mut table, operation);
    }
    Ok((table, scanned))
}

fn apply(table: &mut DataTable, operation: &str) {
    let (verb, rest) = split_verb(operation);
    match verb.as_str() {
        "take" | "limit" => take(table, rest),
        "count" => count(table),
        "project" => project(table, rest),
        "where" | "filter" => filter(table, rest),
        "summarize" => summarize(table, rest),
        "order" | "sort" => order(table, rest),
        "top" => top(table, rest),
        "distinct" => distinct(table, rest),
        _ => {}
    }
}

fn split_verb(operation: &str) -> (String, &str) {
    let operation = operation.trim();
    match operation.split_once(char::is_whitespace) {
        Some((verb, rest)) => (verb.to_ascii_lowercase(), rest.trim()),
        None => (operation.to_ascii_lowercase(), ""),
    }
}

fn take(table: &mut DataTable, rest: &str) {
    if let Some(limit) = rest
        .split_whitespace()
        .next()
        .and_then(|value| value.parse::<usize>().ok())
    {
        table.rows.truncate(limit);
    }
}

fn count(table: &mut DataTable) {
    let count = table.rows.len();
    table.columns = vec![column("Count", "long")];
    table.rows = vec![vec![json!(count)]];
}

fn project(table: &mut DataTable, rest: &str) {
    let names = split_commas(rest);
    if names.is_empty() || names.iter().any(|name| name == "*") {
        return;
    }
    let indices: Vec<usize> = names
        .iter()
        .filter_map(|name| column_index(&table.columns, name))
        .collect();
    if indices.is_empty() {
        return;
    }
    table.columns = indices
        .iter()
        .map(|index| table.columns[*index].clone())
        .collect();
    table.rows = table
        .rows
        .iter()
        .map(|row| {
            indices
                .iter()
                .map(|index| row.get(*index).cloned().unwrap_or(Value::Null))
                .collect()
        })
        .collect();
}

fn column_index(columns: &[Column], name: &str) -> Option<usize> {
    let name = name
        .trim()
        .trim_matches(|c| matches!(c, '[' | ']' | '\'' | '"' | '`'));
    columns
        .iter()
        .position(|column| column.name.eq_ignore_ascii_case(name))
}

fn filter(table: &mut DataTable, expression: &str) {
    let columns = &table.columns;
    table.rows.retain(|row| matches(row, columns, expression));
}

struct Agg {
    name: String,
    function: String,
    column: String,
}

fn summarize(table: &mut DataTable, rest: &str) {
    let (aggregations, groups) = split_ci(rest, " by ").unwrap_or((rest, ""));
    let aggregations: Vec<Agg> = split_commas(aggregations)
        .iter()
        .filter_map(|text| parse_agg(text))
        .collect();
    if aggregations.is_empty() {
        return;
    }
    let group_indices: Vec<usize> = split_commas(groups)
        .iter()
        .filter_map(|name| column_index(&table.columns, name))
        .collect();
    let mut grouped: Vec<(Vec<Value>, Vec<usize>)> = Vec::new();
    for (index, row) in table.rows.iter().enumerate() {
        let key: Vec<Value> = group_indices
            .iter()
            .map(|index| row.get(*index).cloned().unwrap_or(Value::Null))
            .collect();
        match grouped.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, rows)) => rows.push(index),
            None => grouped.push((key, vec![index])),
        }
    }
    if grouped.is_empty() && group_indices.is_empty() {
        grouped.push((Vec::new(), Vec::new()));
    }
    let mut columns: Vec<Column> = aggregations
        .iter()
        .map(|agg| column(&agg.name, agg_kind(table, agg)))
        .collect();
    for index in &group_indices {
        columns.push(table.columns[*index].clone());
    }
    let rows = grouped
        .iter()
        .map(|(key, indices)| {
            let mut row: Vec<Value> = aggregations
                .iter()
                .map(|agg| aggregate(&table.rows, indices, agg, &table.columns))
                .collect();
            row.extend(key.clone());
            row
        })
        .collect();
    table.columns = columns;
    table.rows = rows;
}

fn order(table: &mut DataTable, rest: &str) {
    let keys = sort_keys(table, after_by(rest), true);
    if keys.is_empty() {
        return;
    }
    table
        .rows
        .sort_by(|left, right| compare_rows(left, right, &keys));
}

fn top(table: &mut DataTable, rest: &str) {
    let mut parts = rest.trim().splitn(2, char::is_whitespace);
    let limit = parts
        .next()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let keys = sort_keys(table, after_by(parts.next().unwrap_or("")), true);
    if keys.is_empty() {
        return;
    }
    table
        .rows
        .sort_by(|left, right| compare_rows(left, right, &keys));
    table.rows.truncate(limit);
}

fn distinct(table: &mut DataTable, rest: &str) {
    let names = split_commas(rest);
    let all = names.is_empty() || names.iter().any(|name| name == "*");
    if !all {
        project(table, rest);
    }
    let mut seen: Vec<Vec<Value>> = Vec::new();
    table.rows.retain(|row| match seen.contains(row) {
        true => false,
        false => {
            seen.push(row.clone());
            true
        }
    });
}

/// The columns after `by`, as `order by` and `top` write it.
fn after_by(rest: &str) -> &str {
    let rest = rest.trim();
    match rest.get(..2) {
        Some(prefix) if prefix.eq_ignore_ascii_case("by") => rest[2..].trim(),
        _ => rest,
    }
}

fn sort_keys(table: &DataTable, rest: &str, default_descending: bool) -> Vec<(usize, bool)> {
    split_commas(rest)
        .iter()
        .filter_map(|key| {
            let mut parts = key.split_whitespace();
            let name = parts.next()?;
            let descending = match parts.next() {
                Some(direction) if direction.eq_ignore_ascii_case("asc") => false,
                Some(direction) if direction.eq_ignore_ascii_case("desc") => true,
                _ => default_descending,
            };
            Some((column_index(&table.columns, name)?, descending))
        })
        .collect()
}

fn compare_rows(left: &[Value], right: &[Value], keys: &[(usize, bool)]) -> Ordering {
    for (index, descending) in keys {
        let ordering = ordering(
            left.get(*index).unwrap_or(&Value::Null),
            right.get(*index).unwrap_or(&Value::Null),
        );
        let ordering = match descending {
            true => ordering.reverse(),
            false => ordering,
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    Ordering::Equal
}

fn parse_agg(text: &str) -> Option<Agg> {
    let text = text.trim();
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    if close < open {
        return None;
    }
    let function = text[..open].trim().to_ascii_lowercase();
    let column = text[open + 1..close].trim().to_string();
    let name = match function.as_str() {
        "count" => "count_".to_string(),
        _ => format!("{function}_{}", clean_name(&column)),
    };
    Some(Agg {
        name,
        function,
        column,
    })
}

fn clean_name(name: &str) -> String {
    name.trim()
        .trim_matches(|c| matches!(c, '[' | ']' | '\'' | '"' | '`'))
        .to_string()
}

fn agg_kind(table: &DataTable, agg: &Agg) -> &'static str {
    match agg.function.as_str() {
        "count" | "dcount" => "long",
        "avg" => "real",
        _ => agg_kind_from(&table.columns, agg),
    }
}

fn aggregate(rows: &[Vec<Value>], indices: &[usize], agg: &Agg, columns: &[Column]) -> Value {
    let column = column_index(columns, &agg.column);
    let values = || {
        indices.iter().filter_map(move |index| {
            column.and_then(|column| rows.get(*index)?.get(column).cloned())
        })
    };
    match agg.function.as_str() {
        "count" => json!(indices.len()),
        "dcount" => {
            let mut seen: Vec<Value> = Vec::new();
            for value in values() {
                if !seen.contains(&value) {
                    seen.push(value);
                }
            }
            json!(seen.len())
        }
        "sum" => {
            let sum: f64 = values().filter_map(|value| value.as_f64()).sum();
            match agg_kind_from(columns, agg) {
                "long" => json!(sum as i64),
                _ => json!(sum),
            }
        }
        "avg" => {
            let values: Vec<f64> = values().filter_map(|value| value.as_f64()).collect();
            match values.is_empty() {
                true => Value::Null,
                false => json!(values.iter().sum::<f64>() / values.len() as f64),
            }
        }
        "min" => values().min_by(ordering).unwrap_or(Value::Null),
        "max" => values().max_by(ordering).unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

fn agg_kind_from(columns: &[Column], agg: &Agg) -> &'static str {
    columns
        .iter()
        .find(|column| column.name.eq_ignore_ascii_case(&agg.column))
        .map_or("string", |column| match column.kind.as_str() {
            "long" => "long",
            "real" => "real",
            _ => "string",
        })
}

fn matches(row: &[Value], columns: &[Column], expression: &str) -> bool {
    let mut rest = expression.trim();
    if rest.is_empty() {
        return true;
    }
    loop {
        match split_ci(rest, " and ") {
            Some((condition, tail)) => {
                if !matches_one(row, columns, condition) {
                    return false;
                }
                rest = tail;
            }
            None => return matches_one(row, columns, rest),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Contains,
    StartsWith,
    EndsWith,
    In,
}

fn matches_one(row: &[Value], columns: &[Column], condition: &str) -> bool {
    let condition = condition.trim();
    for (separator, op) in [
        ("==", Op::Eq),
        ("!=", Op::Ne),
        (">=", Op::Ge),
        ("<=", Op::Le),
        (" contains ", Op::Contains),
        (" startswith ", Op::StartsWith),
        (" endswith ", Op::EndsWith),
        (" has ", Op::Contains),
        (" in ", Op::In),
        ("=", Op::Eq),
        (">", Op::Gt),
        ("<", Op::Lt),
    ] {
        if let Some((name, value)) = split_ci(condition, separator) {
            return compare(row, columns, name.trim(), op, value.trim());
        }
    }
    false
}

fn compare(row: &[Value], columns: &[Column], name: &str, op: Op, text: &str) -> bool {
    let Some(index) = column_index(columns, name) else {
        return false;
    };
    let Some(cell) = row.get(index) else {
        return false;
    };
    if op == Op::In {
        let text = text.trim().trim_start_matches('(').trim_end_matches(')');
        return split_commas(text)
            .iter()
            .any(|value| equal(cell, &literal(value)));
    }
    let value = literal(text);
    match op {
        Op::Eq => equal(cell, &value),
        Op::Ne => !equal(cell, &value),
        Op::Gt => ordering(cell, &value) == Ordering::Greater,
        Op::Ge => ordering(cell, &value) != Ordering::Less,
        Op::Lt => ordering(cell, &value) == Ordering::Less,
        Op::Le => ordering(cell, &value) != Ordering::Greater,
        Op::Contains => string_op(cell, &value, |cell, value| cell.contains(value)),
        Op::StartsWith => string_op(cell, &value, |cell, value| cell.starts_with(value)),
        Op::EndsWith => string_op(cell, &value, |cell, value| cell.ends_with(value)),
        Op::In => false,
    }
}

fn string_op(cell: &Value, value: &Value, compare: impl Fn(&str, &str) -> bool) -> bool {
    match (cell.as_str(), value.as_str()) {
        (Some(cell), Some(value)) => compare(&cell.to_lowercase(), &value.to_lowercase()),
        _ => false,
    }
}

fn equal(a: &Value, b: &Value) -> bool {
    if let (Some(a), Some(b)) = (a.as_f64(), b.as_f64()) {
        return a == b;
    }
    a == b
}

fn ordering(a: &Value, b: &Value) -> Ordering {
    if let (Some(a), Some(b)) = (a.as_f64(), b.as_f64()) {
        return a.partial_cmp(&b).unwrap_or(Ordering::Equal);
    }
    match (a.as_str(), b.as_str()) {
        (Some(a), Some(b)) => a.cmp(b),
        _ => a.to_string().cmp(&b.to_string()),
    }
}

fn literal(text: &str) -> Value {
    let text = text.trim();
    let text = text
        .strip_prefix("datetime(")
        .and_then(|text| text.strip_suffix(')'))
        .unwrap_or(text);
    if text.starts_with('"') || text.starts_with('\'') {
        let unquoted = text.trim_matches(|c| c == '"' || c == '\'');
        return json!(unquoted);
    }
    if let Ok(value) = text.parse::<i64>() {
        return json!(value);
    }
    if let Ok(value) = text.parse::<f64>() {
        return json!(value);
    }
    match text.to_ascii_lowercase().as_str() {
        "true" => json!(true),
        "false" => json!(false),
        "null" => Value::Null,
        _ => json!(text),
    }
}

/// Splits at `separator`, ignoring case, and keeps the two sides as written.
fn split_ci<'a>(text: &'a str, separator: &str) -> Option<(&'a str, &'a str)> {
    let lowered = text.to_ascii_lowercase();
    let index = lowered.find(separator)?;
    Some((&text[..index], &text[index + separator.len()..]))
}

/// Splits on commas that are not inside quotes or brackets.
fn split_commas(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0;
    let mut quote = None;
    for c in text.chars() {
        match quote {
            Some(q) => {
                current.push(c);
                if c == q {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => {
                    quote = Some(c);
                    current.push(c);
                }
                '(' | '[' => {
                    depth += 1;
                    current.push(c);
                }
                ')' | ']' => {
                    depth -= 1;
                    current.push(c);
                }
                ',' if depth == 0 => {
                    parts.push(current.trim().to_string());
                    current.clear();
                }
                _ => current.push(c),
            },
        }
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_string());
    }
    parts
}

fn source_table(database: &str, source: &str, depth: usize) -> anyhow::Result<(DataTable, usize)> {
    if depth > 4 {
        bail!("demo: the sample functions call each other too deeply");
    }
    let name = source_name(source);
    if let Some(spec) = specs(database)
        .iter()
        .find(|spec| spec.name.eq_ignore_ascii_case(&name))
    {
        let table = spec.data();
        let scanned = table.rows.len();
        return Ok((table, scanned));
    }
    if let Some(function) = functions(database)
        .iter()
        .find(|function| function.name.eq_ignore_ascii_case(&name))
    {
        let body = expand(function, source);
        return run(database, &body, depth + 1);
    }
    bail!("demo: no sample table called `{name}` in {database}; try StormEvents")
}

/// A stored function's body with its argument put in place.
fn expand(function: &FunctionSpec, source: &str) -> String {
    let body = function
        .body
        .trim()
        .trim_start_matches('{')
        .trim_end_matches('}')
        .trim();
    if function.parameter.is_empty() {
        return body.to_string();
    }
    let call = source.rsplit('.').next().unwrap_or(source);
    match call_arguments(call).first() {
        Some(argument) => body.replace(function.parameter, &kql_literal(argument)),
        None => body.to_string(),
    }
}

fn call_arguments(source: &str) -> Vec<String> {
    let Some(start) = source.find('(') else {
        return Vec::new();
    };
    let Some(end) = source.rfind(')') else {
        return Vec::new();
    };
    if end <= start {
        return Vec::new();
    }
    split_commas(&source[start + 1..end])
}

fn kql_literal(text: &str) -> String {
    let text = text.trim();
    if text.starts_with('"')
        || text.starts_with('\'')
        || text.starts_with("datetime(")
        || text.parse::<f64>().is_ok()
        || text.eq_ignore_ascii_case("true")
        || text.eq_ignore_ascii_case("false")
    {
        return text.to_string();
    }
    format!("\"{text}\"")
}

/// The query split at its pipes, with comments and empty lines left out.
fn pipeline(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if !line.is_empty() && !line.starts_with("//") {
            lines.push(line);
        }
    }
    lines
        .join(" ")
        .split('|')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(String::from)
        .collect()
}

/// The table a query starts from, without its arguments or database prefix.
fn source_name(source: &str) -> String {
    let source = source.trim();
    let source = source.rsplit('.').next().unwrap_or(source).trim();
    let source = source.split('(').next().unwrap_or(source).trim();
    source
        .trim_matches(|c| matches!(c, '[' | ']' | '\'' | '"' | '`'))
        .to_string()
}

fn column(name: &str, kind: &str) -> Column {
    Column {
        name: name.into(),
        kind: kind.into(),
    }
}

#[allow(clippy::too_many_arguments)]
fn storm(
    start: &str,
    end: &str,
    state: &str,
    event: &str,
    injuries: i64,
    deaths: i64,
    damage: i64,
) -> Vec<Value> {
    vec![
        json!(start),
        json!(end),
        json!(state),
        json!(event),
        json!(injuries),
        json!(deaths),
        json!(damage),
    ]
}

fn population_row(state: &str, population: i64, year: i64) -> Vec<Value> {
    vec![json!(state), json!(population), json!(year)]
}

fn daily(day: &str, storms: i64, injuries: i64) -> Vec<Value> {
    vec![json!(day), json!(storms), json!(injuries)]
}

fn sale(date: &str, product: &str, region: &str, quantity: &str, revenue: f64) -> Vec<Value> {
    vec![
        json!(date),
        json!(product),
        json!(region),
        json!(quantity.parse::<i64>().unwrap_or_default()),
        json!(revenue),
    ]
}

fn product(name: &str, category: &str, price: f64) -> Vec<Value> {
    vec![json!(name), json!(category), json!(price)]
}

fn schema_json(database: &str) -> Value {
    let mut tables = Map::new();
    let mut views = Map::new();
    for spec in specs(database) {
        match spec.materialized {
            true => views.insert(spec.name.into(), spec.schema()),
            false => tables.insert(spec.name.into(), spec.schema()),
        };
    }
    let mut stored = Map::new();
    for function in functions(database) {
        stored.insert(function.name.into(), function.schema());
    }
    let mut body = Map::new();
    body.insert("Name".into(), json!(database));
    body.insert("Tables".into(), Value::Object(tables));
    body.insert("MaterializedViews".into(), Value::Object(views));
    body.insert("ExternalTables".into(), Value::Object(Map::new()));
    body.insert("Functions".into(), Value::Object(stored));
    let mut databases = Map::new();
    databases.insert(database.to_string(), Value::Object(body));
    json!({ "Databases": databases })
}

fn response(tables: Vec<DataTable>, scanned: usize) -> QueryResponse {
    let result_size = tables
        .iter()
        .flat_map(|table| &table.rows)
        .flat_map(|row| row.iter())
        .map(|value| value.to_string().len() as u64)
        .sum();
    let extents = u64::from(scanned > 0);
    QueryResponse {
        tables,
        stats: QueryStats {
            execution_time: Some(0.001 + scanned as f64 * 0.0001),
            cpu: Some("00:00:00.0010000".into()),
            peak_memory: Some(64 * 1024 * 1024),
            extents_scanned: Some(extents),
            extents_total: Some(extents),
            rows_scanned: Some(scanned as u64),
            rows_total: Some(scanned as u64),
            result_size: Some(result_size),
        },
        duration: Duration::from_millis(4),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::parse_schema;

    fn tables(response: &QueryResponse) -> &[DataTable] {
        &response.tables
    }

    #[test]
    fn starts_on_the_samples_database_with_a_sample_query() {
        let (state, effects) = start();
        assert_eq!(effects, vec![Effect::ListClusters]);
        assert_eq!(state.reopen, vec![(URI.to_string(), SAMPLES.to_string())]);
        let tab = state.current();
        assert_eq!(tab.cluster.as_deref(), Some(URI));
        assert_eq!(tab.database.as_deref(), Some(SAMPLES));
        assert!(tab.editor.text().contains("StormEvents"));
    }

    #[tokio::test]
    async fn lists_the_demo_cluster() {
        let clusters = DemoManagement.list_clusters(None).await.unwrap();
        assert_eq!(clusters.len(), 1);
        assert_eq!(clusters[0].name, CLUSTER);
        assert_eq!(clusters[0].uri, URI);
    }

    fn runner() -> crate::effects::Runner<DemoManagement, DemoData> {
        crate::effects::Runner::new(DemoManagement, DemoData, None)
    }

    #[tokio::test]
    async fn lists_the_demo_databases_through_the_runner() {
        let msg = runner()
            .run(Effect::ListDatabases {
                cluster: URI.into(),
            })
            .await;
        assert_eq!(
            msg,
            crate::state::Msg::Databases {
                cluster: URI.into(),
                result: Ok(vec![SALES.into(), SAMPLES.into()]),
            }
        );
    }

    #[tokio::test]
    async fn runs_a_sample_query_through_the_runner() {
        let msg = runner()
            .run(Effect::Run {
                id: 1,
                cluster: URI.into(),
                database: SAMPLES.into(),
                text: "StormEvents | take 3".into(),
            })
            .await;
        match msg {
            crate::state::Msg::Ran {
                result: Ok(response),
                ..
            } => assert_eq!(response.tables[0].rows.len(), 3),
            other => panic!("unexpected message: {other:?}"),
        }
    }

    #[test]
    fn lists_the_demo_databases() {
        let response = answer("NetDefaultDB", ".show databases").unwrap();
        assert_eq!(
            crate::schema::parse_databases(tables(&response)).unwrap(),
            vec![SALES.to_string(), SAMPLES.to_string()]
        );
    }

    #[test]
    fn starts_on_a_query_the_demo_can_run() {
        let (state, _) = start();
        let response = answer(SAMPLES, &state.current().editor.text()).unwrap();
        assert_eq!(tables(&response)[0].rows.len(), 4);
    }

    #[test]
    fn loads_the_samples_schema() {
        let response = answer(SAMPLES, &crate::schema::show_schema(SAMPLES)).unwrap();
        let schema = parse_schema(tables(&response)).unwrap();
        let names: Vec<_> = schema
            .tables
            .iter()
            .map(|table| table.name.as_str())
            .collect();
        assert_eq!(names, vec!["PopulationData", "StormEvents"]);
        assert_eq!(schema.materialized_views[0].name, "DailyStorms");
        assert_eq!(schema.functions[0].name, "StormsIn");
    }

    #[test]
    fn loads_the_sales_schema() {
        let response = answer(SALES, &crate::schema::show_schema(SALES)).unwrap();
        let schema = parse_schema(tables(&response)).unwrap();
        let names: Vec<_> = schema
            .tables
            .iter()
            .map(|table| table.name.as_str())
            .collect();
        assert_eq!(names, vec!["Products", "Sales"]);
        assert_eq!(schema.functions[0].name, "RevenueByRegion");
        assert_eq!(schema.functions[0].parameters, "()");
    }

    #[test]
    fn returns_the_rows_of_a_sample_table() {
        let response = answer(SAMPLES, "StormEvents").unwrap();
        assert_eq!(tables(&response)[0].rows.len(), 16);
        assert_eq!(tables(&response)[0].columns[2].name, "State");
    }

    #[test]
    fn takes_only_the_rows_asked_for() {
        let response = answer(SAMPLES, "StormEvents | take 5").unwrap();
        assert_eq!(tables(&response)[0].rows.len(), 5);
    }

    #[test]
    fn counts_the_rows() {
        let response = answer(SAMPLES, "StormEvents | count").unwrap();
        let table = &tables(&response)[0];
        assert_eq!(table.columns[0].name, "Count");
        assert_eq!(table.rows, vec![vec![json!(16)]]);
    }

    #[test]
    fn projects_the_columns_asked_for() {
        let response = answer(SAMPLES, "StormEvents | project State, EventType").unwrap();
        let table = &tables(&response)[0];
        let names: Vec<_> = table
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect();
        assert_eq!(names, vec!["State", "EventType"]);
        assert_eq!(
            table.rows[0],
            vec![json!("Texas"), json!("Thunderstorm Wind")]
        );
    }

    #[test]
    fn filters_rows_by_a_string() {
        let response = answer(SAMPLES, "StormEvents | where State == \"Texas\"").unwrap();
        assert_eq!(tables(&response)[0].rows.len(), 4);
    }

    #[test]
    fn filters_rows_by_a_number() {
        let response = answer(SAMPLES, "StormEvents | where InjuriesDirect > 2").unwrap();
        assert_eq!(tables(&response)[0].rows.len(), 5);
    }

    #[test]
    fn filters_rows_with_contains() {
        let response = answer(SAMPLES, "StormEvents | where EventType contains \"flood\"").unwrap();
        assert_eq!(tables(&response)[0].rows.len(), 3);
    }

    #[test]
    fn filters_rows_with_in() {
        let response = answer(
            SAMPLES,
            "StormEvents | where State in (\"Texas\", \"Florida\")",
        )
        .unwrap();
        assert_eq!(tables(&response)[0].rows.len(), 7);
    }

    #[test]
    fn filters_rows_with_and() {
        let response = answer(
            SAMPLES,
            "StormEvents | where State == \"Texas\" and InjuriesDirect > 0",
        )
        .unwrap();
        assert_eq!(tables(&response)[0].rows.len(), 2);
    }

    fn row_with(table: &DataTable, column: &str, value: &str) -> Vec<Value> {
        let index = table.columns.iter().position(|c| c.name == column).unwrap();
        table
            .rows
            .iter()
            .find(|row| row[index] == json!(value))
            .unwrap()
            .clone()
    }

    #[test]
    fn summarizes_the_count_by_state() {
        let response = answer(SAMPLES, "StormEvents | summarize count() by State").unwrap();
        let table = &tables(&response)[0];
        let names: Vec<_> = table
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect();
        assert_eq!(names, vec!["count_", "State"]);
        assert_eq!(table.rows.len(), 7);
        assert_eq!(row_with(table, "State", "Texas")[0], json!(4));
    }

    #[test]
    fn sums_revenue_by_region() {
        let response = answer(SALES, "Sales | summarize sum(Revenue) by Region").unwrap();
        let table = &tables(&response)[0];
        assert_eq!(table.columns[0].name, "sum_Revenue");
        assert_eq!(row_with(table, "Region", "North")[0], json!(3792.0));
    }

    #[test]
    fn summarizes_without_a_group() {
        let response = answer(SAMPLES, "StormEvents | summarize count()").unwrap();
        assert_eq!(tables(&response)[0].rows, vec![vec![json!(16)]]);
    }

    #[test]
    fn counts_distinct_states() {
        let response = answer(SAMPLES, "StormEvents | summarize dcount(State)").unwrap();
        assert_eq!(tables(&response)[0].rows, vec![vec![json!(7)]]);
    }

    #[test]
    fn orders_rows_by_a_column() {
        let response = answer(SAMPLES, "StormEvents | order by InjuriesDirect desc").unwrap();
        let rows = &tables(&response)[0].rows;
        assert_eq!(rows[0][4], json!(6));
        assert_eq!(rows[1][4], json!(5));
        assert_eq!(rows.last().unwrap()[4], json!(0));
    }

    #[test]
    fn orders_rows_high_to_low_by_default() {
        let response = answer(SAMPLES, "StormEvents | order by InjuriesDirect").unwrap();
        assert_eq!(tables(&response)[0].rows[0][4], json!(6));
    }

    #[test]
    fn orders_rows_low_to_high_when_asked() {
        let response = answer(SAMPLES, "StormEvents | order by InjuriesDirect asc").unwrap();
        assert_eq!(tables(&response)[0].rows[0][4], json!(0));
    }

    #[test]
    fn tops_rows_by_a_column() {
        let response = answer(SAMPLES, "StormEvents | top 3 by DamageProperty").unwrap();
        let rows = &tables(&response)[0].rows;
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0][6], json!(480000));
        assert_eq!(rows[1][6], json!(410000));
        assert_eq!(rows[2][6], json!(320000));
    }

    #[test]
    fn keeps_one_row_for_each_distinct_value() {
        let response = answer(SAMPLES, "StormEvents | distinct State").unwrap();
        let table = &tables(&response)[0];
        assert_eq!(table.columns.len(), 1);
        assert_eq!(table.columns[0].name, "State");
        assert_eq!(table.rows.len(), 7);
    }

    #[test]
    fn sorts_after_summarizing() {
        let response = answer(
            SAMPLES,
            "StormEvents | summarize count() by State | order by count_ desc",
        )
        .unwrap();
        let table = &tables(&response)[0];
        assert_eq!(table.rows[0], vec![json!(4), json!("Texas")]);
    }

    #[test]
    fn expands_a_sample_function() {
        let response = answer(SAMPLES, "StormsIn(\"Texas\") | take 2").unwrap();
        let table = &tables(&response)[0];
        assert_eq!(table.rows.len(), 2);
        assert!(table.rows.iter().all(|row| row[2] == json!("Texas")));
    }

    #[test]
    fn expands_a_function_with_a_database_prefix() {
        let response = answer(
            SAMPLES,
            "database(\"Samples\").StormsIn(\"Texas\") | take 1",
        )
        .unwrap();
        let table = &tables(&response)[0];
        assert_eq!(table.rows.len(), 1);
        assert_eq!(table.rows[0][2], json!("Texas"));
    }

    #[test]
    fn expands_a_sample_function_without_arguments() {
        let response = answer(SALES, "RevenueByRegion() | order by sum_Revenue desc").unwrap();
        let table = &tables(&response)[0];
        assert_eq!(table.rows.len(), 4);
        assert_eq!(table.rows[0][1], json!("East"));
    }

    #[test]
    fn names_the_table_it_cannot_answer_for() {
        let error = answer(SAMPLES, "Missing | take 1").unwrap_err();
        assert!(error.to_string().contains("Missing"));
        assert!(error.to_string().contains("StormEvents"));
    }

    #[test]
    fn every_sample_row_matches_its_columns() {
        for database in databases() {
            for spec in specs(database) {
                let table = spec.data();
                for row in &table.rows {
                    assert_eq!(
                        row.len(),
                        table.columns.len(),
                        "{} has a row of the wrong width",
                        spec.name
                    );
                }
            }
        }
    }
}
