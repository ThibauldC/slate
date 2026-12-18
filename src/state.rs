//! UI-independent workspace state: lazy tree model, stale-request tracking, discard rule.
use crate::fs::Entry;
use std::path::{Path, PathBuf};

/// Monotonic request id. A completion is applied only if its id is still current.
#[derive(Default)]
pub struct Generation(u64);

impl Generation {
    pub fn bump(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }
    pub fn current(&self) -> u64 {
        self.0
    }
    pub fn is_current(&self, g: u64) -> bool {
        self.0 == g
    }
}

/// Whether replacing the buffer needs a discard prompt. `confirmed` is the edit count the user
/// already agreed to discard; typing after that (even during a pending load) asks again.
pub fn needs_prompt(dirty: bool, edits: u64, confirmed: Option<u64>) -> bool {
    dirty && confirmed != Some(edits)
}

/// Whether an action loses work. Switching files loses only unsaved edits; leaving the
/// workspace (folder switch, close, quit) also loses buffers saved in memory.
pub fn would_lose(dirty: bool, has_saved: bool, leaving: bool) -> bool {
    dirty || (leaving && has_saved)
}

pub struct Node {
    pub id: usize,
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub expanded: bool,
    pub loaded: bool,
    pub children: Vec<Node>,
}

/// Tree model keyed by node id. Paths are the stored `PathBuf`s, never rebuilt from labels.
#[derive(Default)]
pub struct Tree {
    pub roots: Vec<Node>,
    next_id: usize,
}

impl Tree {
    pub fn new(entries: Vec<Entry>) -> Self {
        let mut t = Tree::default();
        t.roots = t.make(entries);
        t
    }

    fn make(&mut self, entries: Vec<Entry>) -> Vec<Node> {
        entries
            .into_iter()
            .map(|e| {
                self.next_id += 1;
                Node {
                    id: self.next_id,
                    name: e.name,
                    path: e.path,
                    is_dir: e.is_dir,
                    expanded: false,
                    loaded: false,
                    children: vec![],
                }
            })
            .collect()
    }

    pub fn find_mut(&mut self, id: usize) -> Option<&mut Node> {
        fn go(nodes: &mut [Node], id: usize) -> Option<&mut Node> {
            for n in nodes {
                if n.id == id {
                    return Some(n);
                }
                if let Some(f) = go(&mut n.children, id) {
                    return Some(f);
                }
            }
            None
        }
        go(&mut self.roots, id)
    }

    pub fn id_of_path(&self, p: &Path) -> Option<usize> {
        fn go(nodes: &[Node], p: &Path) -> Option<usize> {
            nodes.iter().find_map(|n| {
                if n.path == p {
                    Some(n.id)
                } else {
                    go(&n.children, p)
                }
            })
        }
        go(&self.roots, p)
    }

    pub fn path_of(&mut self, id: usize) -> Option<PathBuf> {
        self.find_mut(id).map(|n| n.path.clone())
    }

    /// Mark expanded; returns the directory to read if its children were never loaded.
    pub fn expand(&mut self, id: usize) -> Option<PathBuf> {
        let n = self.find_mut(id).filter(|n| n.is_dir)?;
        n.expanded = true;
        (!n.loaded).then(|| n.path.clone())
    }

    pub fn collapse(&mut self, id: usize) {
        if let Some(n) = self.find_mut(id) {
            n.expanded = false;
        }
    }

    pub fn set_children(&mut self, id: usize, entries: Vec<Entry>) {
        let kids = self.make(entries);
        if let Some(n) = self.find_mut(id) {
            n.children = kids;
            n.loaded = true;
        }
    }

    /// A failed read leaves the branch collapsed and retryable.
    pub fn fail(&mut self, id: usize) {
        self.collapse(id);
    }

    pub fn relative<'a>(root: &Path, p: &'a Path) -> &'a Path {
        p.strip_prefix(root).unwrap_or(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, is_dir: bool) -> Entry {
        Entry {
            name: name.into(),
            path: PathBuf::from("/r").join(name),
            is_dir,
        }
    }

    #[test]
    fn stale_generation_is_rejected() {
        let mut g = Generation::default();
        let a = g.bump();
        let b = g.bump();
        assert!(!g.is_current(a));
        assert!(g.is_current(b));
    }

    #[test]
    fn discard_rule() {
        assert!(!needs_prompt(false, 3, None));
        assert!(needs_prompt(true, 3, None));
        assert!(!needs_prompt(true, 3, Some(3))); // confirmed, no new typing
        assert!(needs_prompt(true, 4, Some(3))); // typed during pending load
        assert!(needs_prompt(true, 1, Some(0))); // clean at request, typed during load
        assert!(!needs_prompt(false, 4, Some(3)));
    }

    #[test]
    fn memory_saves_only_guard_leaving() {
        assert!(!would_lose(false, false, true));
        assert!(!would_lose(false, true, false)); // file switch keeps memory saves
        assert!(would_lose(false, true, true)); // quit/close/folder switch drops them
        assert!(would_lose(true, false, false));
    }

    #[test]
    fn lazy_expand_loads_once_and_collapse_keeps_children() {
        let mut t = Tree::new(vec![e("d", true), e("f", false)]);
        let d = t.roots[0].id;
        assert_eq!(t.expand(d), Some(PathBuf::from("/r/d")));
        t.set_children(d, vec![e("x", false)]);
        t.collapse(d);
        assert!(!t.roots[0].expanded);
        assert_eq!(t.expand(d), None); // already loaded, no re-read
        assert_eq!(t.roots[0].children.len(), 1);
        assert_eq!(t.expand(t.roots[1].id), None); // files never expand
    }

    #[test]
    fn same_named_files_keep_distinct_paths() {
        let mut t = Tree::new(vec![e("a", true), e("b", true)]);
        let (a, b) = (t.roots[0].id, t.roots[1].id);
        t.set_children(
            a,
            vec![Entry {
                name: "m.sql".into(),
                path: "/r/a/m.sql".into(),
                is_dir: false,
            }],
        );
        t.set_children(
            b,
            vec![Entry {
                name: "m.sql".into(),
                path: "/r/b/m.sql".into(),
                is_dir: false,
            }],
        );
        let (ma, mb) = (t.roots[0].children[0].id, t.roots[1].children[0].id);
        assert_eq!(t.path_of(ma).unwrap(), PathBuf::from("/r/a/m.sql"));
        assert_eq!(t.path_of(mb).unwrap(), PathBuf::from("/r/b/m.sql"));
    }

    #[test]
    fn failed_expand_is_retryable() {
        let mut t = Tree::new(vec![e("d", true)]);
        let d = t.roots[0].id;
        t.expand(d);
        t.fail(d);
        assert_eq!(t.expand(d), Some(PathBuf::from("/r/d")));
    }
}
