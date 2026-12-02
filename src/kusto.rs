//! Running queries and commands on a Kusto cluster over its REST API.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use azure_core::credentials::TokenCredential;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::credential::cluster_scope;

/// A column of a result table, with its Kusto type such as `string` or `datetime`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    pub kind: String,
}

/// A table of results.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DataTable {
    pub name: String,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Value>>,
}

/// What the cluster says a query cost.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct QueryStats {
    /// Seconds the cluster spent running the query.
    pub execution_time: Option<f64>,
    /// The CPU time used, such as `00:00:00.0156250`.
    pub cpu: Option<String>,
    /// The most memory a node used, in bytes.
    pub peak_memory: Option<u64>,
    pub extents_scanned: Option<u64>,
    pub extents_total: Option<u64>,
    pub rows_scanned: Option<u64>,
    pub rows_total: Option<u64>,
    /// The bytes of the results.
    pub result_size: Option<u64>,
}

/// The tables a query or command returned, and what it cost.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct QueryResponse {
    pub tables: Vec<DataTable>,
    pub stats: QueryStats,
    /// How long the request took, as seen from here.
    pub duration: Duration,
}

/// Runs queries and commands on clusters.
#[allow(async_fn_in_trait)]
pub trait DataPlane {
    /// Runs a query, or a command when it starts with a dot, in a database of a cluster.
    async fn execute(
        &self,
        cluster: &str,
        database: &str,
        text: &str,
    ) -> anyhow::Result<QueryResponse>;
}

/// Whether the text is a control command such as `.show tables`, rather than a query.
pub fn is_command(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("//"))
        .is_some_and(|line| line.starts_with('.'))
}

/// The body of a query or command request.
pub fn request_body(database: &str, text: &str) -> Value {
    json!({ "db": database, "csl": text })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct V1Response {
    tables: Vec<V1Table>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct V1Table {
    table_name: String,
    columns: Vec<V1Column>,
    rows: Vec<Vec<Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct V1Column {
    column_name: String,
    #[serde(default)]
    column_type: Option<String>,
    #[serde(default)]
    data_type: Option<String>,
}

/// Parses the response of a command: every table it returned.
pub fn parse_v1(json: &str) -> anyhow::Result<Vec<DataTable>> {
    let response: V1Response = serde_json::from_str(json).context("reading the response")?;
    Ok(response
        .tables
        .into_iter()
        .map(|table| DataTable {
            name: table.table_name,
            columns: table
                .columns
                .into_iter()
                .map(|column| Column {
                    name: column.column_name,
                    kind: column
                        .column_type
                        .or(column.data_type)
                        .unwrap_or_default()
                        .to_lowercase(),
                })
                .collect(),
            rows: table.rows,
        })
        .collect())
}

/// Parses the frames of a query response: its primary results and what it cost.
pub fn parse_v2(json: &str) -> anyhow::Result<QueryResponse> {
    let frames: Vec<Value> = serde_json::from_str(json).context("reading the response")?;
    let mut response = QueryResponse::default();
    for frame in &frames {
        match frame["FrameType"].as_str() {
            Some("DataTable") => match frame["TableKind"].as_str() {
                Some("PrimaryResult") => response.tables.push(v2_table(frame)?),
                Some("QueryCompletionInformation") => {
                    if let Some(stats) = completion_stats(frame) {
                        response.stats = stats;
                    }
                }
                _ => {}
            },
            Some("DataSetCompletion") if frame["HasErrors"].as_bool() == Some(true) => {
                anyhow::bail!(one_api_error(&frame["OneApiErrors"]))
            }
            _ => {}
        }
    }
    Ok(response)
}

fn v2_table(frame: &Value) -> anyhow::Result<DataTable> {
    let columns = frame["Columns"]
        .as_array()
        .context("a table without columns")?
        .iter()
        .map(|column| Column {
            name: column["ColumnName"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            kind: column["ColumnType"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
        })
        .collect();
    let mut rows = Vec::new();
    for row in frame["Rows"].as_array().context("a table without rows")? {
        match row {
            Value::Array(values) => rows.push(values.clone()),
            // Errors after some rows were sent come as a row of their own
            error => anyhow::bail!(one_api_error(&error["OneApiErrors"])),
        }
    }
    Ok(DataTable {
        name: frame["TableName"].as_str().unwrap_or_default().to_string(),
        columns,
        rows,
    })
}

/// The cost of the query, from the resource consumption event of the completion table.
fn completion_stats(frame: &Value) -> Option<QueryStats> {
    let columns = frame["Columns"].as_array()?;
    let index = |name: &str| columns.iter().position(|c| c["ColumnName"] == name);
    let (event, payload) = (index("EventTypeName")?, index("Payload")?);
    let row = frame["Rows"]
        .as_array()?
        .iter()
        .find(|row| row[event] == "QueryResourceConsumption")?;
    let usage: Value = serde_json::from_str(row[payload].as_str()?).ok()?;
    let resources = &usage["resource_usage"];
    let input = &usage["input_dataset_statistics"];
    Some(QueryStats {
        execution_time: usage["ExecutionTime"].as_f64(),
        cpu: resources["cpu"]["total cpu"].as_str().map(String::from),
        peak_memory: resources["memory"]["peak_per_node"].as_u64(),
        extents_scanned: input["extents"]["scanned"].as_u64(),
        extents_total: input["extents"]["total"].as_u64(),
        rows_scanned: input["rows"]["scanned"].as_u64(),
        rows_total: input["rows"]["total"].as_u64(),
        result_size: usage["dataset_statistics"][0]["table_size"].as_u64(),
    })
}

/// The message of the first error in a `OneApiErrors` list.
fn one_api_error(errors: &Value) -> String {
    errors[0]["error"]
        .as_object()
        .map(|error| error_message(&Value::Object(error.clone())))
        .unwrap_or_else(|| "the query failed".to_string())
}

/// The most telling message of a Kusto error object.
fn error_message(error: &Value) -> String {
    let inner = &error["innererror"];
    [&inner["@message"], &error["@message"], &error["message"]]
        .into_iter()
        .find_map(Value::as_str)
        .unwrap_or("the request failed")
        .to_string()
}

/// Why a request failed, from the body of the failed response.
pub fn parse_error(body: &str) -> String {
    match serde_json::from_str::<Value>(body) {
        Ok(json) if json["error"].is_object() => error_message(&json["error"]),
        _ => body.trim().to_string(),
    }
}

/// Talks to Kusto clusters with Entra ID tokens.
pub struct Kusto {
    http: reqwest::Client,
    credential: Arc<dyn TokenCredential>,
}

impl Kusto {
    pub fn new(credential: Arc<dyn TokenCredential>) -> Self {
        Kusto {
            http: reqwest::Client::new(),
            credential,
        }
    }
}

impl DataPlane for Kusto {
    async fn execute(
        &self,
        cluster: &str,
        database: &str,
        text: &str,
    ) -> anyhow::Result<QueryResponse> {
        let scope = cluster_scope(cluster);
        let token = self
            .credential
            .get_token(&[&scope], None)
            .await
            .with_context(|| format!("getting a token for {cluster}, try `az login`"))?;
        let command = is_command(text);
        let path = if command {
            "v1/rest/mgmt"
        } else {
            "v2/rest/query"
        };
        let url = format!("{}/{path}", cluster.trim_end_matches('/'));
        let started = Instant::now();
        let response = self
            .http
            .post(&url)
            .bearer_auth(token.token.secret())
            .header("Accept", "application/json")
            .header("x-ms-app", "tuikusto")
            .json(&request_body(database, text))
            .send()
            .await
            .with_context(|| format!("connecting to {cluster}"))?;
        let status = response.status();
        let body = response.text().await?;
        if !status.is_success() {
            anyhow::bail!(parse_error(&body));
        }
        let mut result = if command {
            QueryResponse {
                tables: parse_v1(&body)?,
                ..QueryResponse::default()
            }
        } else {
            parse_v2(&body)?
        };
        result.duration = started.elapsed();
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_commands_from_queries() {
        assert!(is_command(".show tables"));
        assert!(is_command("  // list them\n.show databases"));
        assert!(!is_command("StormEvents | take 10"));
        assert!(!is_command("// .show tables\nStormEvents"));
        assert!(!is_command(""));
    }

    #[test]
    fn builds_the_request_body() {
        assert_eq!(
            request_body("Samples", "StormEvents | count"),
            json!({ "db": "Samples", "csl": "StormEvents | count" })
        );
    }

    #[test]
    fn parses_command_tables() {
        let json = r#"{"Tables":[{"TableName":"Table_0",
            "Columns":[{"ColumnName":"DatabaseName","DataType":"String","ColumnType":"string"},
                       {"ColumnName":"IsCurrent","DataType":"Boolean","ColumnType":"bool"}],
            "Rows":[["Samples",false],["Logs",true]]}]}"#;

        let tables = parse_v1(json).unwrap();

        assert_eq!(
            tables,
            vec![DataTable {
                name: "Table_0".into(),
                columns: vec![
                    Column {
                        name: "DatabaseName".into(),
                        kind: "string".into()
                    },
                    Column {
                        name: "IsCurrent".into(),
                        kind: "bool".into()
                    },
                ],
                rows: vec![
                    vec![json!("Samples"), json!(false)],
                    vec![json!("Logs"), json!(true)]
                ],
            }]
        );
    }

    const COMPLETION: &str = r#"{"FrameType":"DataTable","TableId":2,"TableKind":"QueryCompletionInformation","TableName":"QueryCompletionInformation",
        "Columns":[{"ColumnName":"EventTypeName","ColumnType":"string"},{"ColumnName":"Payload","ColumnType":"string"}],
        "Rows":[["QueryInfo","{\"Count\":1,\"Text\":\"Query completed successfully\"}"],
                ["QueryResourceConsumption","{\"ExecutionTime\":0.25,\"resource_usage\":{\"cpu\":{\"total cpu\":\"00:00:00.0156250\"},\"memory\":{\"peak_per_node\":1049472}},\"input_dataset_statistics\":{\"extents\":{\"total\":12,\"scanned\":3},\"rows\":{\"total\":59066,\"scanned\":1500}},\"dataset_statistics\":[{\"table_row_count\":2,\"table_size\":63}]}"]]}"#;

    fn v2(tables: &str) -> String {
        format!(
            r#"[{{"FrameType":"DataSetHeader","IsProgressive":false,"Version":"v2.0"}},
            {{"FrameType":"DataTable","TableId":0,"TableKind":"QueryProperties","TableName":"@ExtendedProperties",
              "Columns":[{{"ColumnName":"TableId","ColumnType":"int"}}],"Rows":[[1]]}},
            {tables},
            {COMPLETION},
            {{"FrameType":"DataSetCompletion","HasErrors":false,"Cancelled":false}}]"#
        )
    }

    #[test]
    fn parses_primary_results() {
        let json = v2(
            r#"{"FrameType":"DataTable","TableId":1,"TableKind":"PrimaryResult","TableName":"PrimaryResult",
               "Columns":[{"ColumnName":"n","ColumnType":"long"},{"ColumnName":"d","ColumnType":"dynamic"}],
               "Rows":[[1,{"k":[1,2]}],[2,null]]}"#,
        );

        let response = parse_v2(&json).unwrap();

        assert_eq!(response.tables.len(), 1);
        let table = &response.tables[0];
        assert_eq!(table.name, "PrimaryResult");
        assert_eq!(table.columns[1].kind, "dynamic");
        assert_eq!(table.rows[0], vec![json!(1), json!({"k": [1, 2]})]);
        assert_eq!(table.rows[1], vec![json!(2), Value::Null]);
    }

    #[test]
    fn keeps_every_primary_result_of_a_batch() {
        let table = r#"{"FrameType":"DataTable","TableKind":"PrimaryResult","TableName":"PrimaryResult",
            "Columns":[{"ColumnName":"x","ColumnType":"long"}],"Rows":[[1]]}"#;
        let json = v2(&format!("{table},{table}"));

        assert_eq!(parse_v2(&json).unwrap().tables.len(), 2);
    }

    #[test]
    fn reads_the_query_cost() {
        let json = v2(
            r#"{"FrameType":"DataTable","TableKind":"PrimaryResult","TableName":"PrimaryResult","Columns":[],"Rows":[]}"#,
        );

        let stats = parse_v2(&json).unwrap().stats;

        assert_eq!(
            stats,
            QueryStats {
                execution_time: Some(0.25),
                cpu: Some("00:00:00.0156250".into()),
                peak_memory: Some(1049472),
                extents_scanned: Some(3),
                extents_total: Some(12),
                rows_scanned: Some(1500),
                rows_total: Some(59066),
                result_size: Some(63),
            }
        );
    }

    #[test]
    fn fails_on_errors_reported_in_the_data() {
        let json = r#"[{"FrameType":"DataSetHeader"},
            {"FrameType":"DataTable","TableKind":"PrimaryResult","TableName":"PrimaryResult",
             "Columns":[{"ColumnName":"x","ColumnType":"long"}],
             "Rows":[[1],{"OneApiErrors":[{"error":{"code":"LimitsExceeded","message":"Request is invalid and cannot be executed.","@message":"Query result set has exceeded the internal record count limit"}}]}]},
            {"FrameType":"DataSetCompletion","HasErrors":true,"Cancelled":false}]"#;

        let error = parse_v2(json).unwrap_err();

        assert_eq!(
            error.to_string(),
            "Query result set has exceeded the internal record count limit"
        );
    }

    #[test]
    fn fails_when_the_completion_reports_errors() {
        let json = r#"[{"FrameType":"DataSetHeader"},
            {"FrameType":"DataSetCompletion","HasErrors":true,"Cancelled":false,
             "OneApiErrors":[{"error":{"code":"E","message":"short","@message":"the long story"}}]}]"#;

        assert_eq!(parse_v2(json).unwrap_err().to_string(), "the long story");
    }

    #[test]
    fn explains_a_failed_request_with_the_inner_error() {
        let body = r#"{"error":{"code":"General_BadRequest","message":"Request is invalid and cannot be executed.",
            "@message":"Request is invalid and cannot be processed: Semantic error: SEM0100: 'where' operator: Failed to resolve column or scalar expression named 'y'",
            "innererror":{"code":"SEM0100","@message":"Semantic error: SEM0100: 'where' operator: Failed to resolve column or scalar expression named 'y'"}}}"#;

        assert_eq!(
            parse_error(body),
            "Semantic error: SEM0100: 'where' operator: Failed to resolve column or scalar expression named 'y'"
        );
    }

    #[test]
    fn explains_a_failed_request_without_an_inner_error() {
        let body = r#"{"error":{"code":"Forbidden","message":"Principal is not authorized"}}"#;

        assert_eq!(parse_error(body), "Principal is not authorized");
    }

    #[test]
    fn explains_a_failed_request_in_plain_text() {
        assert_eq!(parse_error("  Unauthorized\n"), "Unauthorized");
    }

    /// Runs against a real cluster named by `KUSTO_TEST_CLUSTER`, with `az login`:
    /// `KUSTO_TEST_CLUSTER=https://help.kusto.windows.net cargo test -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn talks_to_a_real_cluster() {
        let cluster = std::env::var("KUSTO_TEST_CLUSTER").expect("KUSTO_TEST_CLUSTER");
        let credential = azure_identity::DeveloperToolsCredential::new(None).unwrap();
        let kusto = Kusto::new(credential);

        let databases = kusto
            .execute(&cluster, "NetDefaultDB", ".show databases")
            .await
            .unwrap();
        let names = crate::schema::parse_databases(&databases.tables).unwrap();
        assert!(!names.is_empty());

        let schema = kusto
            .execute(&cluster, &names[0], &crate::schema::show_schema(&names[0]))
            .await
            .unwrap();
        crate::schema::parse_schema(&schema.tables).unwrap();

        let response = kusto
            .execute(&cluster, &names[0], "print n=1, d=dynamic({\"k\":[1]})")
            .await
            .unwrap();
        assert_eq!(response.tables[0].rows[0][0], json!(1));
        assert!(response.stats.execution_time.is_some());

        let error = kusto
            .execute(&cluster, &names[0], "print x | where y > 1")
            .await
            .unwrap_err();
        assert!(error.to_string().contains("SEM0100"), "{error}");
    }
}
