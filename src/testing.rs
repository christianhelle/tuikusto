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
