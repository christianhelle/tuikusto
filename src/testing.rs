//! Test data and in-memory fakes of the control and data planes.

use crate::kusto::Column;
use crate::management::Cluster;
use crate::schema::{Entity, Function, Schema};

/// A cluster named as given, in West Europe.
pub fn cluster(name: &str) -> Cluster {
    Cluster {
        name: name.into(),
        subscription_id: "sub-1".into(),
        resource_group: "rg".into(),
        location: "westeurope".into(),
        uri: format!("https://{name}.kusto.windows.net"),
    }
}

pub fn column(name: &str, kind: &str) -> Column {
    Column {
        name: name.into(),
        kind: kind.into(),
    }
}

/// A database with a table, a materialized view and a function.
pub fn schema() -> Schema {
    Schema {
        tables: vec![Entity {
            name: "StormEvents".into(),
            columns: vec![column("StartTime", "datetime"), column("State", "string")],
        }],
        materialized_views: vec![Entity {
            name: "DailyStorms".into(),
            columns: vec![column("Day", "datetime")],
        }],
        external_tables: Vec::new(),
        functions: vec![Function {
            name: "StormsIn".into(),
            parameters: "(state:string)".into(),
            body: "{ StormEvents | where State == state }".into(),
        }],
    }
}

/// Resource Manager listing the clusters it was given.
pub struct FakeManagement {
    pub clusters: Vec<Cluster>,
}

impl crate::management::Management for FakeManagement {
    async fn list_clusters(&self, _subscription: Option<&str>) -> anyhow::Result<Vec<Cluster>> {
        Ok(self.clusters.clone())
    }
}

/// Clusters answering the queries they were given answers for, and failing the rest.
#[derive(Default)]
pub struct FakeData {
    answers: Vec<(String, crate::kusto::QueryResponse)>,
}

impl FakeData {
    pub fn answering(mut self, text: &str, response: crate::kusto::QueryResponse) -> Self {
        self.answers.push((text.into(), response));
        self
    }
}

impl crate::kusto::DataPlane for FakeData {
    async fn execute(
        &self,
        _cluster: &str,
        _database: &str,
        text: &str,
    ) -> anyhow::Result<crate::kusto::QueryResponse> {
        self.answers
            .iter()
            .find(|(question, _)| question == text)
            .map(|(_, answer)| answer.clone())
            .ok_or_else(|| anyhow::anyhow!("no answer for {text}"))
    }
}
