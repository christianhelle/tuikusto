//! The databases of a cluster and what is in them.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::kusto::{Column, DataTable};

/// Lists the databases of a cluster.
pub const SHOW_DATABASES: &str = ".show databases";

/// The command that describes everything in a database.
pub fn show_schema(database: &str) -> String {
    format!(
        ".show database ['{}'] schema as json",
        database.replace('\'', "\\'")
    )
}

/// A table or materialized view and its columns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub name: String,
    pub columns: Vec<Column>,
}

/// A stored function.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Function {
    pub name: String,
    /// Such as `(from:datetime, to:datetime)`.
    pub parameters: String,
    pub body: String,
}

/// What a database holds.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Schema {
    pub tables: Vec<Entity>,
    pub materialized_views: Vec<Entity>,
    pub external_tables: Vec<Entity>,
    pub functions: Vec<Function>,
}

impl Schema {
    /// The columns of a table, view or external table by its name.
    pub fn columns_of(&self, name: &str) -> Option<&[Column]> {
        self.tables
            .iter()
            .chain(&self.materialized_views)
            .chain(&self.external_tables)
            .find(|entity| entity.name == name)
            .map(|entity| entity.columns.as_slice())
    }
}

/// The database names from the result of `.show databases`.
pub fn parse_databases(tables: &[DataTable]) -> anyhow::Result<Vec<String>> {
    let table = tables.first().context("no databases were returned")?;
    let column = table
        .columns
        .iter()
        .position(|column| column.name == "DatabaseName")
        .context("no DatabaseName column was returned")?;
    let mut names: Vec<String> = table
        .rows
        .iter()
        .filter_map(|row| row.get(column)?.as_str().map(String::from))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    Ok(names)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct JsonSchema {
    databases: std::collections::HashMap<String, JsonDatabase>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct JsonDatabase {
    tables: Option<serde_json::Map<String, Value>>,
    materialized_views: Option<serde_json::Map<String, Value>>,
    external_tables: Option<serde_json::Map<String, Value>>,
    functions: Option<serde_json::Map<String, Value>>,
}

/// The schema from the result of `.show database X schema as json`.
pub fn parse_schema(tables: &[DataTable]) -> anyhow::Result<Schema> {
    let json = tables
        .first()
        .and_then(|table| table.rows.first())
        .and_then(|row| row.first())
        .and_then(Value::as_str)
        .context("no schema was returned")?;
    let schema: JsonSchema = serde_json::from_str(json).context("reading the schema")?;
    let database = schema
        .databases
        .into_values()
        .next()
        .context("the schema has no database")?;
    Ok(Schema {
        tables: entities(database.tables),
        materialized_views: entities(database.materialized_views),
        external_tables: entities(database.external_tables),
        functions: functions(database.functions),
    })
}

fn entities(map: Option<serde_json::Map<String, Value>>) -> Vec<Entity> {
    let mut entities: Vec<Entity> = map
        .unwrap_or_default()
        .into_iter()
        .map(|(name, entity)| Entity {
            name,
            columns: entity["OrderedColumns"]
                .as_array()
                .map(|columns| columns.iter().map(column).collect())
                .unwrap_or_default(),
        })
        .collect();
    entities.sort_by_key(|entity| entity.name.to_lowercase());
    entities
}

fn column(json: &Value) -> Column {
    Column {
        name: json["Name"].as_str().unwrap_or_default().to_string(),
        kind: json["CslType"].as_str().unwrap_or_default().to_string(),
    }
}

fn functions(map: Option<serde_json::Map<String, Value>>) -> Vec<Function> {
    let mut functions: Vec<Function> = map
        .unwrap_or_default()
        .into_iter()
        .map(|(name, function)| {
            let parameters = function["InputParameters"]
                .as_array()
                .map(|parameters| {
                    parameters
                        .iter()
                        .map(|parameter| {
                            let parameter = column(parameter);
                            match parameter.kind.as_str() {
                                "" => parameter.name,
                                kind => format!("{}:{kind}", parameter.name),
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            Function {
                name,
                parameters: format!("({parameters})"),
                body: function["Body"].as_str().unwrap_or_default().to_string(),
            }
        })
        .collect();
    functions.sort_by_key(|function| function.name.to_lowercase());
    functions
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn table(column: &str, rows: Vec<Value>) -> DataTable {
        DataTable {
            name: "Table_0".into(),
            columns: vec![Column {
                name: column.into(),
                kind: "string".into(),
            }],
            rows: rows.into_iter().map(|value| vec![value]).collect(),
        }
    }

    #[test]
    fn quotes_the_database_name() {
        assert_eq!(
            show_schema("Samples"),
            ".show database ['Samples'] schema as json"
        );
        assert_eq!(
            show_schema("it's"),
            ".show database ['it\\'s'] schema as json"
        );
    }

    #[test]
    fn lists_database_names_in_order() {
        let tables = [table(
            "DatabaseName",
            vec![json!("samples"), json!("Logs"), json!("Metrics")],
        )];

        assert_eq!(
            parse_databases(&tables).unwrap(),
            vec!["Logs", "Metrics", "samples"]
        );
    }

    #[test]
    fn parses_tables_views_and_functions() {
        let schema = json!({ "Databases": { "Samples": {
            "Name": "Samples",
            "Tables": {
                "StormEvents": { "Name": "StormEvents", "Folder": "", "DocString": "",
                    "OrderedColumns": [
                        { "Name": "StartTime", "Type": "System.DateTime", "CslType": "datetime" },
                        { "Name": "State", "Type": "System.String", "CslType": "string" }
                    ] },
                "Covid19": { "Name": "Covid19", "OrderedColumns": [] }
            },
            "MaterializedViews": {
                "DailyStorms": { "Name": "DailyStorms", "OrderedColumns": [
                    { "Name": "Day", "Type": "System.DateTime", "CslType": "datetime" }
                ] }
            },
            "ExternalTables": {},
            "Functions": {
                "StormsIn": { "Name": "StormsIn",
                    "InputParameters": [{ "Name": "state", "Type": "System.String", "CslType": "string" }],
                    "Body": "{ StormEvents | where State == state }", "FunctionKind": "Unknown" }
            }
        } } });
        let tables = [table("DatabaseSchema", vec![json!(schema.to_string())])];

        let schema = parse_schema(&tables).unwrap();

        let names: Vec<_> = schema.tables.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, vec!["Covid19", "StormEvents"]);
        assert_eq!(
            schema.columns_of("StormEvents").unwrap()[0],
            Column {
                name: "StartTime".into(),
                kind: "datetime".into()
            }
        );
        assert_eq!(schema.columns_of("DailyStorms").unwrap().len(), 1);
        assert_eq!(
            schema.functions,
            vec![Function {
                name: "StormsIn".into(),
                parameters: "(state:string)".into(),
                body: "{ StormEvents | where State == state }".into(),
            }]
        );
        assert!(schema.external_tables.is_empty());
    }
}
