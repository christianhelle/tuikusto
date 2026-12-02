//! Finding Azure Data Explorer clusters through Azure Resource Manager.

use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// An Azure Data Explorer cluster as returned by Azure Resource Manager.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cluster {
    pub name: String,
    pub subscription_id: String,
    pub resource_group: String,
    pub location: String,
    /// Where queries go, such as `https://mycluster.westeurope.kusto.windows.net`.
    pub uri: String,
}

/// One page of an Azure Resource Manager list response.
#[derive(Debug, PartialEq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_link: Option<String>,
}

/// Control plane operations backed by Azure Resource Manager.
#[allow(async_fn_in_trait)]
pub trait Management {
    /// Lists clusters in one subscription, or in every accessible subscription.
    async fn list_clusters(&self, subscription: Option<&str>) -> anyhow::Result<Vec<Cluster>>;
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListResponse<T> {
    value: Vec<T>,
    next_link: Option<String>,
}

#[derive(Deserialize)]
struct ArmCluster {
    id: String,
    name: String,
    location: String,
    properties: ArmClusterProperties,
}

#[derive(Deserialize)]
struct ArmClusterProperties {
    /// Missing while a cluster is still being created.
    #[serde(default)]
    uri: Option<String>,
}

pub fn parse_clusters(json: &str) -> anyhow::Result<Page<Cluster>> {
    let page = parse_page(json, |arm: ArmCluster| {
        let uri = arm.properties.uri?;
        Some(Cluster {
            subscription_id: id_segment(&arm.id, "subscriptions"),
            resource_group: id_segment(&arm.id, "resourceGroups"),
            name: arm.name,
            location: arm.location,
            uri,
        })
    })?;
    Ok(Page {
        items: page.items.into_iter().flatten().collect(),
        next_link: page.next_link,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArmSubscription {
    subscription_id: String,
}

pub fn parse_subscriptions(json: &str) -> anyhow::Result<Page<String>> {
    parse_page(json, |arm: ArmSubscription| arm.subscription_id)
}

fn parse_page<A: DeserializeOwned, T>(
    json: &str,
    map: impl FnMut(A) -> T,
) -> anyhow::Result<Page<T>> {
    let response: ListResponse<A> = serde_json::from_str(json)?;
    Ok(Page {
        items: response.value.into_iter().map(map).collect(),
        next_link: response.next_link,
    })
}

/// Returns the segment following `key` in an ARM resource id.
fn id_segment(id: &str, key: &str) -> String {
    let mut segments = id.split('/');
    segments
        .by_ref()
        .find(|segment| segment.eq_ignore_ascii_case(key));
    segments.next().unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cluster_list() {
        let json = r#"{
            "value": [{
                "id": "/subscriptions/sub-1/resourceGroups/rg-data/providers/Microsoft.Kusto/Clusters/telemetry",
                "name": "telemetry",
                "location": "West Europe",
                "sku": { "name": "Dev(No SLA)_Standard_E2a_v4", "tier": "Basic" },
                "properties": {
                    "state": "Running",
                    "uri": "https://telemetry.westeurope.kusto.windows.net",
                    "dataIngestionUri": "https://ingest-telemetry.westeurope.kusto.windows.net"
                }
            }]
        }"#;

        let page = parse_clusters(json).unwrap();

        assert_eq!(
            page,
            Page {
                items: vec![Cluster {
                    name: "telemetry".into(),
                    subscription_id: "sub-1".into(),
                    resource_group: "rg-data".into(),
                    location: "West Europe".into(),
                    uri: "https://telemetry.westeurope.kusto.windows.net".into(),
                }],
                next_link: None,
            }
        );
    }

    #[test]
    fn skips_clusters_without_a_uri() {
        let json = r#"{ "value": [{
            "id": "/subscriptions/sub-1/resourceGroups/rg/providers/Microsoft.Kusto/Clusters/new",
            "name": "new", "location": "West Europe", "properties": { "state": "Creating" }
        }] }"#;

        assert!(parse_clusters(json).unwrap().items.is_empty());
    }

    #[test]
    fn keeps_next_link_for_paging() {
        let json = r#"{ "value": [], "nextLink": "https://management.azure.com/next?page=2" }"#;

        let page = parse_clusters(json).unwrap();

        assert_eq!(
            page.next_link.as_deref(),
            Some("https://management.azure.com/next?page=2")
        );
    }

    #[test]
    fn parses_subscription_ids() {
        let json = r#"{ "value": [
            { "id": "/subscriptions/sub-1", "subscriptionId": "sub-1", "displayName": "Production" },
            { "id": "/subscriptions/sub-2", "subscriptionId": "sub-2", "displayName": "Dev" }
        ] }"#;

        let page = parse_subscriptions(json).unwrap();

        assert_eq!(page.items, vec!["sub-1".to_string(), "sub-2".to_string()]);
    }
}
