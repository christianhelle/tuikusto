//! The clusters, their databases and what is in them, as a tree to browse.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::management::Cluster;
use crate::schema::Schema;

/// Something that is read in the background.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Load<T> {
    #[default]
    NotLoaded,
    Loading,
    Loaded(T),
    Failed(String),
}

impl<T> Load<T> {
    pub fn loaded(&self) -> Option<&T> {
        match self {
            Load::Loaded(value) => Some(value),
            _ => None,
        }
    }

    pub fn loaded_mut(&mut self) -> Option<&mut T> {
        match self {
            Load::Loaded(value) => Some(value),
            _ => None,
        }
    }
}

/// The groups a database's schema is shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Folder {
    Tables,
    MaterializedViews,
    ExternalTables,
    Functions,
}

impl Folder {
    pub const ALL: [Folder; 4] = [
        Folder::Tables,
        Folder::MaterializedViews,
        Folder::ExternalTables,
        Folder::Functions,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Folder::Tables => "Tables",
            Folder::MaterializedViews => "Materialized Views",
            Folder::ExternalTables => "External Tables",
            Folder::Functions => "Functions",
        }
    }

    /// How many items of the folder the schema has.
    fn count(self, schema: &Schema) -> usize {
        match self {
            Folder::Tables => schema.tables.len(),
            Folder::MaterializedViews => schema.materialized_views.len(),
            Folder::ExternalTables => schema.external_tables.len(),
            Folder::Functions => schema.functions.len(),
        }
    }
}

/// A database of a cluster, and which of its parts are open.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DatabaseNode {
    pub name: String,
    pub open: bool,
    pub schema: Load<Schema>,
    pub open_folders: BTreeSet<Folder>,
    /// Tables and views showing their columns.
    pub open_entities: BTreeSet<(Folder, String)>,
}

impl DatabaseNode {
    pub fn new(name: String) -> Self {
        DatabaseNode {
            name,
            ..DatabaseNode::default()
        }
    }
}

/// A cluster and its databases.
#[derive(Debug, Clone, PartialEq)]
pub struct ClusterNode {
    pub cluster: Cluster,
    pub open: bool,
    pub databases: Load<Vec<DatabaseNode>>,
}

impl ClusterNode {
    pub fn new(cluster: Cluster) -> Self {
        ClusterNode {
            cluster,
            open: false,
            databases: Load::NotLoaded,
        }
    }

    pub fn database(&self, name: &str) -> Option<&DatabaseNode> {
        self.databases.loaded()?.iter().find(|db| db.name == name)
    }

    pub fn database_mut(&mut self, name: &str) -> Option<&mut DatabaseNode> {
        self.databases
            .loaded_mut()?
            .iter_mut()
            .find(|db| db.name == name)
    }
}

/// What a row of the tree stands for, by its place in the tree.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Cluster(usize),
    Database(usize, usize),
    Folder(usize, usize, Folder),
    /// A table, materialized view or external table.
    Entity(usize, usize, Folder, usize),
    Column(usize, usize, Folder, usize, usize),
    Function(usize, usize, usize),
    /// A note such as `loading…` or an error, under the node it is about.
    Note,
}

impl Node {
    /// The cluster and database the node is in, if any.
    pub fn place(&self) -> Option<(usize, Option<usize>)> {
        match *self {
            Node::Cluster(c) => Some((c, None)),
            Node::Database(c, d)
            | Node::Folder(c, d, _)
            | Node::Entity(c, d, _, _)
            | Node::Column(c, d, _, _, _)
            | Node::Function(c, d, _) => Some((c, Some(d))),
            Node::Note => None,
        }
    }
}

/// What the row is: a name to put in a query, or a note.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RowKind {
    Container,
    Name,
    Note,
    Error,
}

/// One line of the tree as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub depth: usize,
    pub node: Node,
    pub label: String,
    /// Shown dimmed after the label, such as a column's type.
    pub detail: String,
    /// Whether it is open, for rows that open.
    pub open: Option<bool>,
    pub kind: RowKind,
}

/// The tree of clusters and the selected row.
#[derive(Debug, Default)]
pub struct Tree {
    pub clusters: Load<Vec<ClusterNode>>,
    pub selected: usize,
    /// The first row shown.
    pub top: usize,
}

fn note<T>(load: &Load<T>, depth: usize) -> Option<Row> {
    let (label, kind) = match load {
        Load::Loading => ("loading…".to_string(), RowKind::Note),
        Load::Failed(error) => (format!("error: {error}"), RowKind::Error),
        _ => return None,
    };
    Some(Row {
        depth,
        node: Node::Note,
        label,
        detail: String::new(),
        open: None,
        kind,
    })
}

impl Tree {
    pub fn cluster(&self, index: usize) -> Option<&ClusterNode> {
        self.clusters.loaded()?.get(index)
    }

    pub fn cluster_mut(&mut self, index: usize) -> Option<&mut ClusterNode> {
        self.clusters.loaded_mut()?.get_mut(index)
    }

    pub fn database(&self, cluster: usize, database: usize) -> Option<&DatabaseNode> {
        self.cluster(cluster)?.databases.loaded()?.get(database)
    }

    pub fn database_mut(&mut self, cluster: usize, database: usize) -> Option<&mut DatabaseNode> {
        self.cluster_mut(cluster)?
            .databases
            .loaded_mut()?
            .get_mut(database)
    }

    /// The cluster with this URI, by its index.
    pub fn cluster_by_uri(&self, uri: &str) -> Option<usize> {
        self.clusters
            .loaded()?
            .iter()
            .position(|node| node.cluster.uri == uri)
    }

    /// The rows of the open parts of the tree, from the top.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let clusters = match &self.clusters {
            Load::Loaded(clusters) => clusters,
            other => {
                rows.extend(note(other, 0));
                return rows;
            }
        };
        if clusters.is_empty() {
            rows.push(Row {
                depth: 0,
                node: Node::Note,
                label: "no clusters found".into(),
                detail: String::new(),
                open: None,
                kind: RowKind::Note,
            });
        }
        for (c, cluster) in clusters.iter().enumerate() {
            rows.push(Row {
                depth: 0,
                node: Node::Cluster(c),
                label: cluster.cluster.name.clone(),
                detail: cluster.cluster.location.clone(),
                open: Some(cluster.open),
                kind: RowKind::Container,
            });
            if !cluster.open {
                continue;
            }
            let databases = match &cluster.databases {
                Load::Loaded(databases) => databases,
                other => {
                    rows.extend(note(other, 1));
                    continue;
                }
            };
            for (d, database) in databases.iter().enumerate() {
                rows.push(Row {
                    depth: 1,
                    node: Node::Database(c, d),
                    label: database.name.clone(),
                    detail: String::new(),
                    open: Some(database.open),
                    kind: RowKind::Container,
                });
                if database.open {
                    database_rows(&mut rows, c, d, database);
                }
            }
        }
        rows
    }
}

fn database_rows(rows: &mut Vec<Row>, c: usize, d: usize, database: &DatabaseNode) {
    let schema = match &database.schema {
        Load::Loaded(schema) => schema,
        other => {
            rows.extend(note(other, 2));
            return;
        }
    };
    for folder in Folder::ALL {
        let count = folder.count(schema);
        if count == 0 {
            continue;
        }
        let open = database.open_folders.contains(&folder);
        rows.push(Row {
            depth: 2,
            node: Node::Folder(c, d, folder),
            label: folder.label().into(),
            detail: count.to_string(),
            open: Some(open),
            kind: RowKind::Container,
        });
        if !open {
            continue;
        }
        if folder == Folder::Functions {
            for (f, function) in schema.functions.iter().enumerate() {
                rows.push(Row {
                    depth: 3,
                    node: Node::Function(c, d, f),
                    label: function.name.clone(),
                    detail: function.parameters.clone(),
                    open: None,
                    kind: RowKind::Name,
                });
            }
            continue;
        }
        let entities = match folder {
            Folder::Tables => &schema.tables,
            Folder::MaterializedViews => &schema.materialized_views,
            _ => &schema.external_tables,
        };
        for (e, entity) in entities.iter().enumerate() {
            let open = database
                .open_entities
                .contains(&(folder, entity.name.clone()));
            rows.push(Row {
                depth: 3,
                node: Node::Entity(c, d, folder, e),
                label: entity.name.clone(),
                detail: String::new(),
                open: Some(open),
                kind: RowKind::Name,
            });
            if open {
                for (k, column) in entity.columns.iter().enumerate() {
                    rows.push(Row {
                        depth: 4,
                        node: Node::Column(c, d, folder, e, k),
                        label: column.name.clone(),
                        detail: column.kind.clone(),
                        open: None,
                        kind: RowKind::Name,
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{cluster, schema};

    fn labels(tree: &Tree) -> Vec<String> {
        tree.rows()
            .into_iter()
            .map(|row| format!("{}{}", "  ".repeat(row.depth), row.label))
            .collect()
    }

    #[test]
    fn shows_loading_before_the_clusters_come() {
        let tree = Tree {
            clusters: Load::Loading,
            ..Tree::default()
        };
        assert_eq!(labels(&tree), vec!["loading…"]);
    }

    #[test]
    fn shows_closed_clusters() {
        let tree = Tree {
            clusters: Load::Loaded(vec![
                ClusterNode::new(cluster("help")),
                ClusterNode::new(cluster("logs")),
            ]),
            ..Tree::default()
        };
        assert_eq!(labels(&tree), vec!["help", "logs"]);
    }

    #[test]
    fn shows_open_parts_down_to_columns() {
        let mut database = DatabaseNode::new("Samples".into());
        database.open = true;
        database.schema = Load::Loaded(schema());
        database.open_folders.insert(Folder::Tables);
        database.open_folders.insert(Folder::Functions);
        database
            .open_entities
            .insert((Folder::Tables, "StormEvents".into()));
        let mut node = ClusterNode::new(cluster("help"));
        node.open = true;
        node.databases = Load::Loaded(vec![database, DatabaseNode::new("Other".into())]);
        let tree = Tree {
            clusters: Load::Loaded(vec![node]),
            ..Tree::default()
        };

        assert_eq!(
            labels(&tree),
            vec![
                "help",
                "  Samples",
                "    Tables",
                "      StormEvents",
                "        StartTime",
                "        State",
                "    Materialized Views",
                "    Functions",
                "      StormsIn",
                "  Other",
            ]
        );
        let rows = tree.rows();
        assert_eq!(rows[4].detail, "datetime");
        assert_eq!(rows[4].node, Node::Column(0, 0, Folder::Tables, 0, 0));
        assert_eq!(rows[2].detail, "1");
    }

    #[test]
    fn notes_a_failed_load_under_its_node() {
        let mut node = ClusterNode::new(cluster("help"));
        node.open = true;
        node.databases = Load::Failed("Forbidden".into());
        let tree = Tree {
            clusters: Load::Loaded(vec![node]),
            ..Tree::default()
        };

        let rows = tree.rows();
        assert_eq!(rows[1].label, "error: Forbidden");
        assert_eq!(rows[1].kind, RowKind::Error);
    }
}
