//! The derived link graph, backlinks, tags and search index.

use std::collections::{BTreeSet, HashMap};

use nomoji_vault::VaultPath;

/// Links between notes, queryable by target.
#[derive(Debug, Default)]
pub struct LinkGraph {
    backlinks: HashMap<VaultPath, BTreeSet<VaultPath>>,
}

impl LinkGraph {
    pub fn add_link(&mut self, from: VaultPath, to: VaultPath) {
        self.backlinks.entry(to).or_default().insert(from);
    }

    /// Notes that link to `target`, in path order.
    pub fn backlinks(&self, target: &VaultPath) -> impl Iterator<Item = &VaultPath> {
        self.backlinks.get(target).into_iter().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_links_from_one_note_count_once() {
        let [a, b, target] = ["A.md", "B.md", "T.md"].map(|path| VaultPath::new(path).unwrap());
        let mut graph = LinkGraph::default();
        graph.add_link(b.clone(), target.clone());
        graph.add_link(a.clone(), target.clone());
        graph.add_link(a.clone(), target.clone());
        assert_eq!(graph.backlinks(&target).collect::<Vec<_>>(), [&a, &b]);
        assert_eq!(graph.backlinks(&a).count(), 0);
    }
}
