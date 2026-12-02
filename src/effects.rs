//! Runs the background work that updates ask for.

use std::cell::RefCell;

use crate::cache::ClusterCache;
use crate::clipboard::Clipboard;
use crate::kusto::DataPlane;
use crate::management::Management;
use crate::schema::{SHOW_DATABASES, parse_databases, parse_schema, show_schema};
use crate::state::{Effect, Msg};

/// The database commands that are not about one database run in.
const DEFAULT_DATABASE: &str = "NetDefaultDB";

/// Does background work against Resource Manager and the clusters.
pub struct Runner<M, D> {
    management: M,
    data: D,
    subscription: Option<String>,
    /// Where listed clusters are saved for the next run.
    cluster_cache: Option<ClusterCache>,
    clipboard: RefCell<Clipboard>,
}

/// An error with its causes, on one line.
fn explain(error: anyhow::Error) -> String {
    format!("{error:#}")
}

impl<M: Management, D: DataPlane> Runner<M, D> {
    pub fn new(management: M, data: D, subscription: Option<String>) -> Self {
        Runner {
            management,
            data,
            subscription,
            cluster_cache: None,
            clipboard: RefCell::default(),
        }
    }

    pub fn with_cluster_cache(mut self, cache: ClusterCache) -> Self {
        self.cluster_cache = Some(cache);
        self
    }

    /// Does the work and says how it went.
    pub async fn run(&self, effect: Effect) -> Msg {
        match effect {
            Effect::ListClusters => {
                let result = self
                    .management
                    .list_clusters(self.subscription.as_deref())
                    .await;
                if let (Ok(clusters), Some(cache)) = (&result, &self.cluster_cache) {
                    // A list that cannot be saved only costs the next run its head start
                    let _ = cache.save(clusters);
                }
                Msg::Clusters(result.map_err(explain))
            }
            Effect::ListDatabases { cluster } => {
                let result = self
                    .data
                    .execute(&cluster, DEFAULT_DATABASE, SHOW_DATABASES)
                    .await
                    .and_then(|response| parse_databases(&response.tables));
                Msg::Databases {
                    cluster,
                    result: result.map_err(explain),
                }
            }
            Effect::LoadSchema { cluster, database } => {
                let result = self
                    .data
                    .execute(&cluster, &database, &show_schema(&database))
                    .await
                    .and_then(|response| parse_schema(&response.tables));
                Msg::Schema {
                    cluster,
                    database,
                    result: result.map_err(explain),
                }
            }
            Effect::Run {
                id,
                cluster,
                database,
                text,
            } => Msg::Ran {
                id,
                result: self
                    .data
                    .execute(&cluster, &database, &text)
                    .await
                    .map_err(explain),
            },
            Effect::Copy(text) => {
                Msg::Copied(self.clipboard.borrow_mut().copy(text).map_err(explain))
            }
            Effect::Save { path, contents } => {
                let result = std::fs::write(&path, contents)
                    .map_err(|error| format!("saving {path}: {error}"));
                Msg::Saved { path, result }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kusto::{DataTable, QueryResponse};
    use crate::testing::{FakeData, FakeManagement, cluster, column};
    use serde_json::json;

    fn runner(data: FakeData) -> Runner<FakeManagement, FakeData> {
        Runner::new(
            FakeManagement {
                clusters: vec![cluster("help")],
            },
            data,
            None,
        )
    }

    #[tokio::test]
    async fn lists_clusters_and_saves_them() {
        let dir = tempfile::tempdir().unwrap();
        let cache = ClusterCache::in_dir_named(dir.path(), "clusters", None);
        let runner = runner(FakeData::default()).with_cluster_cache(cache);

        let msg = runner.run(Effect::ListClusters).await;

        assert_eq!(msg, Msg::Clusters(Ok(vec![cluster("help")])));
        let cache = ClusterCache::in_dir_named(dir.path(), "clusters", None);
        assert_eq!(cache.load(), Some(vec![cluster("help")]));
    }

    #[tokio::test]
    async fn lists_databases_with_a_command() {
        let data = FakeData::default().answering(
            ".show databases",
            QueryResponse {
                tables: vec![DataTable {
                    name: "Table_0".into(),
                    columns: vec![column("DatabaseName", "string")],
                    rows: vec![vec![json!("Samples")]],
                }],
                ..QueryResponse::default()
            },
        );

        let msg = runner(data)
            .run(Effect::ListDatabases {
                cluster: "https://help.kusto.windows.net".into(),
            })
            .await;

        assert_eq!(
            msg,
            Msg::Databases {
                cluster: "https://help.kusto.windows.net".into(),
                result: Ok(vec!["Samples".into()]),
            }
        );
    }

    #[tokio::test]
    async fn reports_why_a_query_failed() {
        let msg = runner(FakeData::default())
            .run(Effect::Run {
                id: 7,
                cluster: "https://help.kusto.windows.net".into(),
                database: "Samples".into(),
                text: "nope".into(),
            })
            .await;

        assert_eq!(
            msg,
            Msg::Ran {
                id: 7,
                result: Err("no answer for nope".into())
            }
        );
    }

    #[tokio::test]
    async fn saves_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("q.kql").to_string_lossy().into_owned();

        let msg = runner(FakeData::default())
            .run(Effect::Save {
                path: path.clone(),
                contents: "print 1".into(),
            })
            .await;

        assert_eq!(
            msg,
            Msg::Saved {
                path: path.clone(),
                result: Ok(())
            }
        );
        assert_eq!(std::fs::read_to_string(path).unwrap(), "print 1");
    }
}
