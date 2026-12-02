//! The screen as the last run left it: query tabs and open databases.

use serde::{Deserialize, Serialize};

use crate::management::Cluster;
use crate::state::{AppState, Effect, QueryTab};

/// Bumped when the snapshot changes shape, so older ones are left alone.
pub const VERSION: u32 = 1;

/// A query tab as saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabSnapshot {
    pub cluster: Option<String>,
    pub cluster_name: String,
    pub database: Option<String>,
    pub text: String,
    pub path: Option<String>,
    pub saved: String,
}

/// What a run saves for the next one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u32,
    pub tabs: Vec<TabSnapshot>,
    pub tab: usize,
    pub tree_hidden: bool,
    /// Databases open in the tree, by cluster URI and name.
    pub open: Vec<(String, String)>,
}

impl AppState {
    /// What to save of the state for the next run.
    pub fn snapshot(&self) -> Snapshot {
        let open = self
            .tree
            .clusters
            .loaded()
            .into_iter()
            .flatten()
            .filter(|node| node.open)
            .flat_map(|node| {
                node.databases
                    .loaded()
                    .into_iter()
                    .flatten()
                    .filter(|database| database.open)
                    .map(|database| (node.cluster.uri.clone(), database.name.clone()))
            })
            .collect();
        Snapshot {
            version: VERSION,
            tabs: self
                .tabs
                .iter()
                .map(|tab| TabSnapshot {
                    cluster: tab.cluster.clone(),
                    cluster_name: tab.cluster_name.clone(),
                    database: tab.database.clone(),
                    text: tab.editor.text(),
                    path: tab.path.clone(),
                    saved: tab.saved.clone(),
                })
                .collect(),
            tab: self.tab,
            tree_hidden: self.tree_hidden,
            open,
        }
    }

    /// The app as the last run left it, listing the clusters again and
    /// opening the databases that were open.
    pub fn restore(snapshot: Snapshot, cached: Option<Vec<Cluster>>) -> (Self, Vec<Effect>) {
        let (mut state, effects) = AppState::with_clusters(cached);
        let tabs: Vec<QueryTab> = snapshot
            .tabs
            .into_iter()
            .map(|saved| {
                let mut tab = QueryTab {
                    cluster: saved.cluster,
                    cluster_name: saved.cluster_name,
                    database: saved.database,
                    path: saved.path,
                    saved: saved.saved,
                    ..QueryTab::default()
                };
                tab.editor.set_text(&saved.text);
                tab
            })
            .collect();
        if !tabs.is_empty() {
            state.tab = snapshot.tab.min(tabs.len() - 1);
            state.tabs = tabs;
        }
        state.tree_hidden = snapshot.tree_hidden;
        state.reopen = snapshot.open;
        (state, effects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Event, Msg, update};
    use crate::testing::cluster;

    fn saved() -> Snapshot {
        Snapshot {
            version: VERSION,
            tabs: vec![
                TabSnapshot {
                    cluster: Some("https://help.kusto.windows.net".into()),
                    cluster_name: "help".into(),
                    database: Some("Samples".into()),
                    text: "StormEvents\n| take 10".into(),
                    path: None,
                    saved: String::new(),
                },
                TabSnapshot {
                    cluster: None,
                    cluster_name: String::new(),
                    database: None,
                    text: "print 1".into(),
                    path: Some("q.kql".into()),
                    saved: "print 1".into(),
                },
            ],
            tab: 1,
            tree_hidden: false,
            open: vec![("https://help.kusto.windows.net".into(), "Samples".into())],
        }
    }

    #[test]
    fn restores_the_tabs() {
        let (state, effects) = AppState::restore(saved(), Some(vec![cluster("help")]));

        assert_eq!(effects, vec![Effect::ListClusters]);
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.tab, 1);
        assert_eq!(state.tabs[0].editor.text(), "StormEvents\n| take 10");
        assert_eq!(state.tabs[0].title(), "help.Samples");
        assert_eq!(state.tabs[1].title(), "q.kql");
    }

    #[test]
    fn saves_what_it_restored_once_the_tree_opens_again() {
        let (mut state, _) = AppState::restore(saved(), None);
        update(
            &mut state,
            Event::Msg(Msg::Clusters(Ok(vec![cluster("help")]))),
        );
        update(
            &mut state,
            Event::Msg(Msg::Databases {
                cluster: "https://help.kusto.windows.net".into(),
                result: Ok(vec!["Samples".into()]),
            }),
        );

        assert_eq!(state.snapshot(), saved());
    }

    #[test]
    fn keeps_a_tab_when_none_were_saved() {
        let snapshot = Snapshot {
            tabs: Vec::new(),
            ..saved()
        };
        let (state, _) = AppState::restore(snapshot, None);
        assert_eq!(state.tabs.len(), 1);
        assert_eq!(state.tab, 0);
    }
}
