//! Remembers things between runs, such as the cluster list, so they show before Azure answers.

use std::marker::PhantomData;
use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::management::Cluster;
use crate::session::{Snapshot, VERSION};

/// The folder tuikusto keeps its caches in, such as `%LOCALAPPDATA%\tuikusto` on Windows.
pub fn user_dir() -> Option<PathBuf> {
    Some(dirs::cache_dir()?.join("tuikusto"))
}

/// The cluster list saved in a file.
pub type ClusterCache = JsonCache<Vec<Cluster>>;

/// A value saved in a JSON file, with one file per subscription filter.
pub struct JsonCache<T> {
    path: PathBuf,
    value: PhantomData<T>,
}

impl ClusterCache {
    /// The cache in the user's cache folder.
    pub fn for_user(subscription: Option<&str>) -> Option<Self> {
        Some(Self::in_dir_named(user_dir()?, "clusters", subscription))
    }
}

/// The screen as the last run left it, saved in a file.
pub struct SessionCache(JsonCache<Snapshot>);

impl SessionCache {
    /// The session in the user's cache folder, next to the cluster list.
    pub fn for_user(subscription: Option<&str>) -> Option<Self> {
        Some(Self::in_dir(user_dir()?, subscription))
    }

    pub fn in_dir(dir: impl Into<PathBuf>, subscription: Option<&str>) -> Self {
        SessionCache(JsonCache::in_dir_named(dir, "session", subscription))
    }

    /// The session saved last time, unless another version of tuikusto saved it.
    pub fn load(&self) -> Option<Snapshot> {
        self.0.load().filter(|snapshot| snapshot.version == VERSION)
    }

    pub fn save(&self, snapshot: &Snapshot) -> anyhow::Result<()> {
        self.0.save(snapshot)
    }
}

impl<T: Serialize + DeserializeOwned> JsonCache<T> {
    /// The cache called `name` in the given folder.
    pub fn in_dir_named(dir: impl Into<PathBuf>, name: &str, subscription: Option<&str>) -> Self {
        let file = match subscription {
            // Kept to characters that are safe in a file name on every platform
            Some(id) => {
                let id: String = id
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect();
                format!("{name}-{id}.json")
            }
            None => format!("{name}.json"),
        };
        JsonCache {
            path: dir.into().join(file),
            value: PhantomData,
        }
    }

    /// The value saved last time, if there is one that can be read.
    pub fn load(&self) -> Option<T> {
        let text = std::fs::read_to_string(&self.path).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self, value: &T) -> anyhow::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Written aside first, so a run that stops halfway leaves the old value readable
        let partial = self.path.with_extension("json.tmp");
        std::fs::write(&partial, serde_json::to_string(value)?)?;
        std::fs::rename(&partial, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::cluster;

    fn cache(dir: &std::path::Path, subscription: Option<&str>) -> ClusterCache {
        ClusterCache::in_dir_named(dir, "clusters", subscription)
    }

    #[test]
    fn loads_the_clusters_it_saved() {
        let dir = tempfile::tempdir().unwrap();
        let clusters = vec![cluster("help"), cluster("logs")];

        cache(dir.path(), None).save(&clusters).unwrap();

        assert_eq!(cache(dir.path(), None).load(), Some(clusters));
    }

    #[test]
    fn has_nothing_before_the_first_save() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(cache(dir.path(), None).load(), None);
    }

    #[test]
    fn ignores_a_file_it_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("clusters.json"), "not json").unwrap();
        assert_eq!(cache(dir.path(), None).load(), None);
    }

    #[test]
    fn keeps_a_separate_list_per_subscription() {
        let dir = tempfile::tempdir().unwrap();
        cache(dir.path(), None)
            .save(&vec![cluster("help"), cluster("logs")])
            .unwrap();
        cache(dir.path(), Some("sub-2"))
            .save(&vec![cluster("logs")])
            .unwrap();

        assert_eq!(cache(dir.path(), None).load().unwrap().len(), 2);
        assert_eq!(cache(dir.path(), Some("sub-2")).load().unwrap().len(), 1);
    }

    #[test]
    fn creates_its_folder_on_first_save() {
        let dir = tempfile::tempdir().unwrap();
        let cache = cache(&dir.path().join("tuikusto"), None);
        cache.save(&vec![cluster("help")]).unwrap();
        assert_eq!(cache.load(), Some(vec![cluster("help")]));
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            version: VERSION,
            tabs: Vec::new(),
            tab: 0,
            tree_hidden: true,
            open: vec![("https://help.kusto.windows.net".into(), "Samples".into())],
        }
    }

    #[test]
    fn loads_the_session_it_saved() {
        let dir = tempfile::tempdir().unwrap();
        let session = SessionCache::in_dir(dir.path(), None);
        session.save(&snapshot()).unwrap();
        assert_eq!(session.load(), Some(snapshot()));
    }

    #[test]
    fn ignores_a_session_saved_by_another_version() {
        let dir = tempfile::tempdir().unwrap();
        let session = SessionCache::in_dir(dir.path(), None);
        session
            .save(&Snapshot {
                version: VERSION + 1,
                ..snapshot()
            })
            .unwrap();
        assert_eq!(session.load(), None);
    }
}
