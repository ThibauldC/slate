//! UI-independent workspace state: lazy tree model, stale-request tracking, tab closing.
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

/// Highlighting language for a file, by extension. Names must match grammars enabled in Cargo.toml.
pub fn language_for(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext.to_ascii_lowercase().as_str() {
        "sql" => "sql",
        "rs" => "rust",
        "py" | "pyi" => "python",
        "yml" | "yaml" => "yaml",
        "md" | "markdown" => "markdown",
        "toml" => "toml",
        "json" | "jsonc" => "json",
        _ => "text",
    }
}

/// Pretty-print JSON or YAML. `None` when the file type has no formatter.
pub fn format(path: &Path, text: &str) -> Option<Result<String, String>> {
    match language_for(path) {
        // shortcut: serde_json drops comments, so JSONC with comments fails to parse; add a CST formatter if needed.
        "json" => Some(
            serde_json::from_str::<serde_json::Value>(text)
                .and_then(|v| serde_json::to_string_pretty(&v))
                .map(|s| s + "\n")
                .map_err(|e| e.to_string()),
        ),
        "yaml" => Some(
            pretty_yaml::format_text(text, &Default::default()).map_err(|e| e.to_string()),
        ),
        _ => None,
    }
}

/// Markdown files can switch to a rendered preview.
pub fn is_markdown(path: &Path) -> bool {
    language_for(path) == "markdown"
}

/// Tab to activate after closing `closed`, given the active tab before and the count after.
/// Closing the active tab moves to its right neighbour, else the new last tab.
pub fn after_close(active: Option<usize>, closed: usize, remaining: usize) -> Option<usize> {
    let active = active?;
    if remaining == 0 {
        return None;
    }
    Some(if active > closed {
        active - 1
    } else if active == closed {
        closed.min(remaining - 1)
    } else {
        active
    })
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
    fn close_picks_neighbour() {
        assert_eq!(after_close(Some(1), 1, 2), Some(1)); // [a,B,c] -> [a,C]
        assert_eq!(after_close(Some(2), 2, 2), Some(1)); // last closed -> new last
        assert_eq!(after_close(Some(2), 0, 2), Some(1)); // left of active shifts index
        assert_eq!(after_close(Some(0), 2, 2), Some(0)); // right of active: unchanged
        assert_eq!(after_close(Some(0), 0, 0), None);
        assert_eq!(after_close(None, 0, 1), None);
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
    fn language_by_extension() {
        let l = |p: &str| language_for(Path::new(p));
        assert_eq!(l("/r/models/orders.SQL"), "sql");
        assert_eq!(l("dbt_project.yml"), "yaml");
        assert_eq!(l("src/main.rs"), "rust");
        assert_eq!(l("/r/my.dir/Makefile"), "text");
        assert_eq!(l("notes.unknown"), "text");
    }

    #[test]
    fn formats_json_and_yaml() {
        let f = |p: &str, t: &str| format(Path::new(p), t);
        assert_eq!(f("a.json", r#"{"b":1,"a":[1,2]}"#).unwrap().unwrap(), "{\n  \"b\": 1,\n  \"a\": [\n    1,\n    2\n  ]\n}\n");
        assert!(f("a.json", "{oops").unwrap().is_err());
        assert_eq!(f("a.yml", "a:   1\nb:\n    - x\n").unwrap().unwrap(), "a: 1\nb:\n  - x\n");
        assert!(f("a.sql", "select 1").is_none());
    }

    #[test]
    fn markdown_detection() {
        assert!(is_markdown(Path::new("README.MD")));
        assert!(is_markdown(Path::new("a/b.markdown")));
        assert!(!is_markdown(Path::new("a.rs")));
        assert!(!is_markdown(Path::new("md")));
    }

    #[test]
    fn mapped_languages_have_grammars() {
        use gpui_kit::component::highlighter::LanguageRegistry;
        for ext in ["sql", "rs", "py", "yml", "md", "toml", "json"] {
            let name = language_for(Path::new("f").with_extension(ext).as_path());
            let grammar = LanguageRegistry::singleton().language(name);
            assert!(grammar.is_some_and(|g| g.language.is_some()), "{name}");
        }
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
