//! Slate: GPUI editor proof of concept. Files are written only on an explicit save (⌘S).
extern crate gpui_kit as gpui;
mod fs;
mod state;

use gpui_kit::assets::Assets;
use gpui_kit::component::{
    ActiveTheme, IconName, Selectable as _, Sizable, Theme, ThemeMode,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Editor, EditorState, InputEvent, RopeExt as _},
    list::ListItem,
    resizable::{h_resizable, resizable_panel},
    status_bar::StatusBar,
    tab::{Tab, TabBar},
    text::TextView,
    tree::{TreeEvent, TreeItem, TreeState, tree},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use state::{Generation, Node, Tree, after_close, is_markdown, language_for};
use std::{path::PathBuf, time::Duration};

actions!(
    slate,
    [
        Quit,
        OpenFolder,
        ToggleTheme,
        Save,
        CloseTab,
        NextTab,
        PrevTab,
        TogglePreview,
        Format
    ]
);

const FONT: &str = "OpenMono Nerd";

/// Nerd Font glyph and color for a tree entry.
fn glyph(name: &str, is_dir: bool, expanded: bool, cx: &App) -> (&'static str, Hsla) {
    let t = cx.theme();
    if is_dir {
        return (if expanded { "\u{f115}" } else { "\u{f114}" }, t.blue);
    }
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    match ext.as_deref().unwrap_or(name) {
        "sql" => ("\u{f1c0}", t.yellow),
        "rs" => ("\u{e7a8}", t.red_light),
        "py" => ("\u{e73c}", t.blue_light),
        "md" => ("\u{e73e}", t.cyan),
        "yml" | "yaml" => ("\u{e6a8}", t.magenta),
        "json" => ("\u{e60b}", t.yellow_light),
        "toml" => ("\u{e6b2}", t.green_light),
        "js" | "mjs" => ("\u{e74e}", t.yellow),
        "ts" | "tsx" => ("\u{e628}", t.blue),
        "html" => ("\u{e736}", t.red),
        "css" => ("\u{e749}", t.blue_light),
        "lock" => ("\u{f023}", t.muted_foreground),
        n if n.starts_with(".git") => ("\u{e702}", t.red),
        _ => ("\u{ea7b}", t.muted_foreground),
    }
}

/// One open file. Each tab owns its editor, so undo history and scroll survive switching.
struct OpenFile {
    path: PathBuf,
    editor: Entity<EditorState>,
    dirty: bool,
    /// Edits since open; a save clears `dirty` only if no typing happened during it.
    edits: u64,
    saving: bool,
    /// File state last compared with the buffer; `None` until the first check.
    stamp: Option<fs::Stamp>,
    /// Show rendered markdown instead of the editor; the buffer is untouched.
    preview: bool,
    _sub: Subscription,
}

struct Workspace {
    focus: FocusHandle,
    root: Option<PathBuf>,
    model: Tree,
    tree_state: Entity<TreeState>,
    tabs: Vec<OpenFile>,
    active: Option<usize>,
    notice: Option<String>,
    root_gen: Generation,
    file_gen: Generation,
    prompting: bool,
    tab_scroll: ScrollHandle,
    _subs: Vec<Subscription>,
}

type Then = Box<dyn FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

impl Workspace {
    fn new(path_arg: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tree_state = cx.new(|cx| TreeState::new(cx));
        let _subs = vec![cx.subscribe(&tree_state, |this, _, ev: &TreeEvent, cx| {
            let (id, expand) = match ev {
                TreeEvent::Expanded(id) => (id, true),
                TreeEvent::Collapsed(id) => (id, false),
            };
            let Ok(id) = id.parse::<usize>() else { return };
            if !expand {
                this.model.collapse(id);
            } else if let Some(dir) = this.model.expand(id) {
                this.load_dir(id, dir, cx);
            }
        })];
        let mut this = Self {
            focus: cx.focus_handle(),
            root: None,
            model: Tree::default(),
            tree_state,
            tabs: Vec::new(),
            active: None,
            notice: None,
            root_gen: Generation::default(),
            file_gen: Generation::default(),
            prompting: false,
            tab_scroll: ScrollHandle::new(),
            _subs,
        };
        if let Some(p) = path_arg {
            // A file argument shows its parent folder, with the file open.
            match p.parent().filter(|_| p.is_file()) {
                Some(dir) => {
                    let p = std::path::absolute(&p).unwrap_or_else(|_| p.clone());
                    let dir = p.parent().unwrap_or(dir).to_path_buf();
                    this.set_root(dir, Some(p), window, cx);
                }
                None => this.set_root(p, None, window, cx),
            }
        }
        this
    }

    fn any_dirty(&self) -> bool {
        self.tabs.iter().any(|t| t.dirty)
    }

    fn current(&self) -> Option<&OpenFile> {
        self.active.and_then(|ix| self.tabs.get(ix))
    }

    /// Run `then` now, or after the user agrees to discard unsaved edits when `loses_edits`.
    fn guard(
        &mut self,
        loses_edits: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: Then,
    ) {
        if !loses_edits {
            return then(self, window, cx);
        }
        if self.prompting {
            return;
        }
        self.prompting = true;
        let rx = window.prompt(
            PromptLevel::Warning,
            "Discard unsaved edits?",
            Some("Save with ⌘S first to keep them."),
            &["Discard", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let answer = rx.await.unwrap_or(1);
            this.update_in(cx, |this, window, cx| {
                this.prompting = false;
                if answer == 0 {
                    then(this, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn open_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            // Cancel (None) and picker errors leave the workspace untouched.
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.guard(
                    this.any_dirty(),
                    window,
                    cx,
                    Box::new(move |this, window, cx| this.switch_root(path, window, cx)),
                );
            })
            .ok();
        })
        .detach();
    }

    fn switch_root(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.set_root(path, None, window, cx);
    }

    /// Validate by listing the root off-thread; only a successful, current result replaces the workspace.
    /// `open` is a file to open once the root has loaded (loading clears the tabs).
    fn set_root(
        &mut self,
        path: PathBuf,
        open: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = std::path::absolute(&path).unwrap_or(path);
        let g = self.root_gen.bump();
        cx.spawn_in(window, async move |this, cx| {
            let p = path.clone();
            let listing = cx
                .background_executor()
                .spawn(async move { fs::list_dir(&p) })
                .await;
            this.update_in(cx, |this, window, cx| {
                if !this.root_gen.is_current(g) {
                    return;
                }
                match listing {
                    Err(e) => {
                        this.notice = Some(format!("Cannot open folder {}: {e}", path.display()))
                    }
                    Ok(entries) => {
                        this.file_gen.bump(); // cancel pending file loads from the old root
                        this.root = Some(path);
                        this.model = Tree::new(entries);
                        this.tabs.clear();
                        this.active = None;
                        this.notice = None;
                        this.refresh_tree(cx);
                        if let Some(file) = open {
                            this.open_file(file, window, cx);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_dir(&mut self, id: usize, dir: PathBuf, cx: &mut Context<Self>) {
        let g = self.root_gen.current();
        cx.spawn(async move |this, cx| {
            let d = dir.clone();
            let listing = cx
                .background_executor()
                .spawn(async move { fs::list_dir(&d) })
                .await;
            this.update(cx, |this, cx| {
                if !this.root_gen.is_current(g) {
                    return;
                }
                match listing {
                    Ok(entries) => {
                        this.model.set_children(id, entries);
                        this.notice = None;
                    }
                    Err(e) => {
                        this.model.fail(id);
                        this.notice = Some(format!("Cannot read {}: {e}", dir.display()));
                    }
                }
                this.refresh_tree(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn refresh_tree(&mut self, cx: &mut Context<Self>) {
        fn items(nodes: &[Node]) -> Vec<TreeItem> {
            nodes
                .iter()
                .map(|n| {
                    TreeItem::new(n.id.to_string(), n.name.clone())
                        .folder(n.is_dir)
                        .expanded(n.expanded)
                        .children(items(&n.children))
                })
                .collect()
        }
        let items = items(&self.model.roots);
        let selected = self.current().and_then(|t| self.model.id_of_path(&t.path));
        self.tree_state.update(cx, |t, cx| {
            t.set_items(items, cx);
            if let Some(ix) = selected.and_then(|id| t.index_of(&id.to_string().into())) {
                t.set_selected_index(Some(ix), cx);
            }
        });
    }

    /// Activate the file's tab, or load it into a new tab. Only the latest request wins.
    fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let g = self.file_gen.bump();
        if let Some(ix) = self.tabs.iter().position(|t| t.path == path) {
            return self.activate(ix, window, cx);
        }
        cx.spawn_in(window, async move |this, cx| {
            let p = path.clone();
            let text = cx
                .background_executor()
                .spawn(async move { fs::read_text(&p) })
                .await;
            this.update_in(cx, |this, window, cx| {
                if !this.file_gen.is_current(g) {
                    return; // a later selection superseded this one
                }
                match text {
                    Err(e) => {
                        this.notice = Some(format!("Cannot open {}: {e}", this.display(&path)));
                        cx.notify();
                    }
                    Ok(text) => this.add_tab(path, text, window, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    fn add_tab(
        &mut self,
        path: PathBuf,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = cx.new(|cx| {
            let mut e = EditorState::new(window, cx)
                .language(language_for(&path))
                .line_number(true)
                .indent_guides(false)
                .soft_wrap(false);
            e.set_value(text, window, cx); // fresh undo history, emits no Change
            e
        });
        let _sub = cx.subscribe(&editor, |this, editor, ev: &InputEvent, cx| {
            if !matches!(ev, InputEvent::Change) {
                return;
            }
            if let Some(t) = this.tabs.iter_mut().find(|t| t.editor == editor) {
                t.edits += 1;
                t.dirty = true;
                cx.notify();
            }
        });
        self.tabs.push(OpenFile {
            path,
            editor,
            dirty: false,
            edits: 0,
            saving: false,
            stamp: None,
            preview: false,
            _sub,
        });
        self.activate(self.tabs.len() - 1, window, cx);
    }

    /// Every second, reload unmodified tabs whose file was changed by another process.
    fn watch_files(&self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let Ok(open) = this.update(cx, |this, _| {
                    this.tabs
                        .iter()
                        .filter(|t| !t.dirty && !t.saving)
                        .map(|t| (t.path.clone(), t.stamp, t.edits))
                        .collect::<Vec<_>>()
                }) else {
                    return;
                };
                let changed = cx
                    .background_executor()
                    .spawn(async move {
                        open.into_iter()
                            .filter_map(|(path, seen, edits)| {
                                let (stamp, text) = fs::read_if_changed(&path, seen)?;
                                Some((path, edits, stamp, text))
                            })
                            .collect::<Vec<_>>()
                    })
                    .await;
                if changed.is_empty() {
                    continue;
                }
                this.update_in(cx, |this, window, cx| {
                    for (path, edits, stamp, text) in changed {
                        // Skip tabs closed or typed in during the read.
                        if let Some(t) = this
                            .tabs
                            .iter_mut()
                            .find(|t| t.path == path && t.edits == edits && !t.saving)
                        {
                            t.stamp = Some(stamp);
                            reload(&t.editor, text, window, cx);
                        }
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(ix) else { return };
        tab.editor.update(cx, |e, cx| e.focus(window, cx));
        self.active = Some(ix);
        self.notice = None;
        self.refresh_tree(cx);
        cx.notify();
    }

    /// Step the active tab by `delta`, wrapping around.
    fn cycle(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(ix), n) = (self.active, self.tabs.len()) else {
            return;
        };
        self.activate(
            (ix as isize + delta).rem_euclid(n as isize) as usize,
            window,
            cx,
        );
    }

    /// Close a tab, asking first if it has unsaved edits.
    fn close_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(ix) else { return };
        let path = tab.path.clone();
        self.guard(
            tab.dirty,
            window,
            cx,
            Box::new(move |this, window, cx| {
                // Look up again: tabs may have changed while the prompt was open.
                let Some(ix) = this.tabs.iter().position(|t| t.path == path) else {
                    return;
                };
                this.tabs.remove(ix);
                match after_close(this.active, ix, this.tabs.len()) {
                    Some(next) => this.activate(next, window, cx),
                    None => {
                        this.active = None;
                        this.refresh_tree(cx);
                        cx.notify();
                    }
                }
            }),
        );
    }

    /// Flip Edit/Preview on the active markdown tab.
    fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active.and_then(|ix| self.tabs.get_mut(ix)) else {
            return;
        };
        if !is_markdown(&tab.path) {
            return;
        }
        tab.preview = !tab.preview;
        if !tab.preview {
            tab.editor.update(cx, |e, cx| e.focus(window, cx));
        }
        cx.notify();
    }

    /// Pretty-print the active JSON/YAML buffer as one undoable edit. Other files fall through to ⌘F search.
    fn format(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.current() else {
            return cx.propagate();
        };
        let editor = tab.editor.clone();
        let text = editor.read(cx).value().to_string();
        match state::format(&tab.path, &text) {
            None => cx.propagate(),
            Some(Err(e)) => {
                self.notice = Some(format!("Cannot format {}: {e}", self.display(&tab.path)));
                cx.notify();
            }
            Some(Ok(pretty)) => {
                self.notice = None;
                if pretty != text {
                    editor.update(cx, |e, cx| {
                        let pos = e.cursor_position();
                        e.replace_all(pretty, window, cx);
                        e.set_cursor_position(pos, window, cx);
                    });
                }
                cx.notify();
            }
        }
    }

    /// Write the buffer to its file off the UI thread. Typing during the write keeps it dirty.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.active.and_then(|ix| self.tabs.get_mut(ix)) else {
            return;
        };
        if tab.saving {
            return;
        }
        tab.saving = true;
        let path = tab.path.clone();
        let text = tab.editor.read(cx).value().to_string();
        let edits = tab.edits;
        cx.spawn_in(window, async move |this, cx| {
            let p = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { fs::write_text(&p, &text) })
                .await;
            this.update(cx, |this, cx| {
                // The tab may have been closed during the write; the file is saved either way.
                let tab = this.tabs.iter_mut().find(|t| t.path == path);
                match result {
                    Err(e) => {
                        if let Some(t) = tab {
                            t.saving = false;
                        }
                        this.notice = Some(format!("Cannot save {}: {e}", this.display(&path)))
                    }
                    Ok(()) => {
                        if let Some(t) = tab {
                            t.saving = false;
                            t.dirty &= t.edits != edits;
                        }
                        this.notice = None;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn display(&self, path: &std::path::Path) -> String {
        match &self.root {
            Some(r) => Tree::relative(r, path).display().to_string(),
            None => path.display().to_string(),
        }
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let root_name = self
            .root
            .as_ref()
            .map(|r| {
                r.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| r.display().to_string())
            })
            .unwrap_or_else(|| "No folder".into());
        let body = if self.root.is_some() {
            tree(&self.tree_state, move |ix, entry, _sel, _w, cx| {
                let item = entry.item().clone();
                let is_file = !entry.is_folder();
                let (icon, color) = glyph(&item.label, !is_file, entry.is_expanded(), cx);
                let chevron = match (is_file, entry.is_expanded()) {
                    (true, _) => " ",
                    (false, true) => "\u{eab4}",
                    (false, false) => "\u{eab6}",
                };
                let muted = cx.theme().muted_foreground;
                let view = view.clone();
                view.update(cx, |_, cx| {
                    ListItem::new(ix)
                        .w_full()
                        .h(px(22.))
                        .py_0()
                        .pr_2()
                        .rounded(px(4.))
                        .text_size(px(12.))
                        .pl(px(4.) + px(12.) * entry.depth())
                        .child(
                            h_flex()
                                .gap_1p5()
                                .overflow_hidden()
                                .child(div().w(px(12.)).text_color(muted).child(chevron))
                                .child(div().text_color(color).child(icon))
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .child(item.label.clone()),
                                ),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if !is_file {
                                return;
                            }
                            let Some(id) = item.id.parse::<usize>().ok() else {
                                return;
                            };
                            if let Some(path) = this.model.path_of(id) {
                                this.open_file(path, window, cx);
                            }
                        }))
                })
            })
            .px_1()
            .py_1()
            .flex_1()
            .into_any_element()
        } else {
            v_flex()
                .p_4()
                .gap_3()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("No folder open.")
                .child(
                    Button::new("open-folder-empty")
                        .label("Open Folder…")
                        .small()
                        .primary()
                        .on_click(cx.listener(|this, _, window, cx| this.open_folder(window, cx))),
                )
                .into_any_element()
        };
        v_flex()
            .size_full()
            .bg(cx.theme().sidebar)
            .child(
                h_flex()
                    .h(px(34.))
                    .pl_3()
                    .pr_1()
                    .gap_2()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().muted_foreground)
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(root_name.to_uppercase()),
                    )
                    .child(
                        h_flex()
                            .child(
                                Button::new("toggle-theme")
                                    .label(if cx.theme().mode.is_dark() {
                                        "\u{f0599}"
                                    } else {
                                        "\u{f0594}"
                                    })
                                    .tooltip("Toggle Light/Dark (⌘⇧L)")
                                    .xsmall()
                                    .ghost()
                                    .on_click(|_, window, cx| {
                                        window.dispatch_action(Box::new(ToggleTheme), cx)
                                    }),
                            )
                            .child(
                                Button::new("open-folder")
                                    .icon(IconName::FolderOpen)
                                    .tooltip("Open Folder… (⌘O)")
                                    .xsmall()
                                    .ghost()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_folder(window, cx)
                                    })),
                            ),
                    ),
            )
            .child(body)
    }

    fn main_pane(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(current) = self.current() else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_3()
                .text_color(cx.theme().muted_foreground)
                .child(
                    div()
                        .text_size(px(56.))
                        .text_color(cx.theme().border)
                        .child("\u{f1c0}"),
                )
                .child(div().text_sm().child("Select a file to view and edit it"))
                .child(
                    div()
                        .text_xs()
                        .opacity(0.7)
                        .child("⌘O  Open Folder    ⌘Q  Quit"),
                )
                .into_any_element();
        };
        let tabs = self.tabs.iter().enumerate().map(|(ix, t)| {
            let name = t
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let (icon, color) = glyph(&name, false, false, cx);
            // A dirty tab shows ● in place of the close button until hovered, like most editors.
            let close = Button::new(("close-tab", ix))
                .icon(IconName::Close)
                .xsmall()
                .ghost()
                .tooltip("Close (⌘W)")
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_tab(ix, window, cx)
                }));
            Tab::new()
                .label(name)
                .prefix(div().pl_2().text_color(color).child(icon))
                .suffix(
                    h_flex()
                        .pr_1()
                        .gap_0p5()
                        .items_center()
                        .when(t.dirty, |h| {
                            h.child(div().text_color(cx.theme().warning).child("●"))
                        })
                        .when(is_markdown(&t.path), |h| {
                            h.child(
                                Button::new(("preview-tab", ix))
                                    .icon(IconName::Eye)
                                    .xsmall()
                                    .ghost()
                                    .selected(t.preview)
                                    .tooltip("Toggle Preview (⌘⇧V)")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.activate(ix, window, cx);
                                        this.toggle_preview(window, cx)
                                    })),
                            )
                        })
                        .child(close),
                )
        });
        let bar = TabBar::new("tabs")
            .track_scroll(&self.tab_scroll)
            .selected_index(self.active.unwrap_or(0))
            .on_click(cx.listener(|this, ix: &usize, window, cx| this.activate(*ix, window, cx)))
            .children(tabs);
        let rel = self.display(&current.path);
        let status = StatusBar::new()
            .left(if current.saving {
                "saving…"
            } else if current.dirty {
                "● modified — ⌘S to save"
            } else {
                "saved"
            })
            .left(
                div()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(rel),
            )
            .right(if is_markdown(&current.path) {
                format!("{} · MD", if current.preview { "PREVIEW" } else { "EDIT" })
            } else {
                current
                    .path
                    .extension()
                    .map(|e| e.to_string_lossy().to_uppercase())
                    .unwrap_or_else(|| "TEXT".into())
            });
        let body = if current.preview {
            let text = current.editor.read(cx).value();
            let dir = current.path.parent().map(|d| d.to_path_buf());
            let md_dir = dir.clone();
            let view = cx.entity();
            div()
                .id("md-scroll")
                .flex_1()
                .min_h_0()
                .p_4()
                .child(
                    TextView::markdown(("md-preview", self.active.unwrap_or(0)), text)
                        .scrollable(true)
                        .image_source(move |uri| {
                            let s = uri.as_ref();
                            match (s.contains("://") || s.starts_with("data:"), &dir) {
                                (false, Some(d)) => d.join(s).into(),
                                _ => uri.clone().into(),
                            }
                        })
                        .on_link_click(move |url, _, window, cx| {
                            let url = url.as_ref();
                            if url.starts_with("http://") || url.starts_with("https://") {
                                cx.open_url(url);
                            } else if let (Some(d), false) = (&md_dir, url.contains("://")) {
                                let rel = url.split('#').next().unwrap_or("");
                                if is_markdown(std::path::Path::new(rel)) {
                                    let p = d.join(rel);
                                    view.update(cx, |this, cx| this.open_file(p, window, cx));
                                }
                            }
                        }),
                )
                .into_any_element()
        } else {
            Editor::new(&current.editor)
                .bordered(false)
                .p_0()
                .h(relative(1.))
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(cx.theme().mono_font_size)
                .into_any_element()
        };
        v_flex()
            .size_full()
            .child(bar)
            .child(body)
            .child(status)
            .into_any_element()
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut col = v_flex()
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground);
        col = col.on_action(
            cx.listener(|this, _: &OpenFolder, window, cx| this.open_folder(window, cx)),
        );
        col = col.on_action(|_: &ToggleTheme, _, cx| {
            let mode = if cx.theme().mode.is_dark() {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            apply_theme(mode, cx);
        });
        col = col.on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)));
        col = col.on_action(cx.listener(|this, _: &Format, window, cx| this.format(window, cx)));
        col = col.on_action(cx.listener(|this, _: &CloseTab, window, cx| {
            if let Some(ix) = this.active {
                this.close_tab(ix, window, cx);
            }
        }));
        col = col.on_action(
            cx.listener(|this, _: &TogglePreview, window, cx| this.toggle_preview(window, cx)),
        );
        col = col.on_action(cx.listener(|this, _: &NextTab, window, cx| this.cycle(1, window, cx)));
        col =
            col.on_action(cx.listener(|this, _: &PrevTab, window, cx| this.cycle(-1, window, cx)));
        col = col.on_action(cx.listener(|this, _: &Quit, window, cx| {
            this.guard(this.any_dirty(), window, cx, Box::new(|_, _, cx| cx.quit()));
        }));
        if let Some(n) = &self.notice {
            col = col.child(
                div()
                    .px_3()
                    .py_1p5()
                    .text_xs()
                    .bg(cx.theme().danger)
                    .text_color(gpui::white())
                    .child(n.clone()),
            );
        }
        col.child(
            h_resizable("main")
                .child(
                    resizable_panel()
                        .size(px(260.))
                        .size_range(px(160.)..px(600.))
                        .child(self.sidebar(cx)),
                )
                .child(resizable_panel().child(self.main_pane(cx))),
        )
    }
}

/// Show new file contents, keeping cursor and scroll. Undo restarts from the new text.
fn reload(editor: &Entity<EditorState>, text: String, window: &mut Window, cx: &mut App) {
    editor.update(cx, |e, cx| {
        if e.value().as_ref() == text {
            return;
        }
        let (pos, scroll) = (e.cursor_position(), e.scroll_offset());
        e.set_value(text, window, cx); // emits no Change, so the tab stays unmodified
        let offset = e.text().position_to_offset(&pos);
        e.set_selected_range(offset..offset, cx); // unlike set_cursor_position, does not take focus
        e.set_scroll_offset(scroll, cx);
    });
}

/// Switch mode, then re-apply fonts and Slate's palette over the base theme.
fn apply_theme(mode: ThemeMode, cx: &mut App) {
    Theme::change(mode, None, cx);
    Theme::update(cx, |t| {
        t.font_family = FONT.into();
        t.mono_font_family = FONT.into();
        t.font_size = px(14.);
        t.mono_font_size = px(13.);
        t.radius = px(6.);
        let c = &mut t.colors;
        // [background, foreground, muted, sidebar, border, accent, accent_hover, hover]
        let [bg, fg, muted, side, border, accent, accent_hover, hover] = if mode.is_dark() {
            [
                0x1a1b26ff, 0xc0caf5ff, 0x737aa2ff, 0x16161eff, 0x24263aff, 0x7aa2f7ff, 0x89b0ffff,
                0xffffff0a,
            ]
        } else {
            [
                0xf7f7fbff, 0x343b58ff, 0x8a8fa8ff, 0xebedf3ff, 0xdcdfe8ff, 0x2e5cd6ff, 0x3d6be0ff,
                0x0000000a,
            ]
        };
        c.background = rgba(bg).into();
        c.foreground = rgba(fg).into();
        c.muted_foreground = rgba(muted).into();
        c.sidebar = rgba(side).into();
        c.status_bar = rgba(side).into();
        c.border = rgba(border).into();
        c.status_bar_border = rgba(border).into();
        c.primary = rgba(accent).into();
        c.caret = rgba(accent).into();
        c.primary_hover = rgba(accent_hover).into();
        c.primary_foreground = rgba(if mode.is_dark() { side } else { 0xffffffff }).into();
        c.selection = rgba(accent & 0xffffff00 | 0x44).into();
        c.list_active = rgba(accent & 0xffffff00 | 0x26).into();
        c.scrollbar_thumb = rgba(accent & 0xffffff00 | 0x33).into();
        c.list_hover = rgba(hover).into();
        c.list_active_border = rgba(0).into();
        c.scrollbar = rgba(0).into();
        c.warning = rgba(if mode.is_dark() {
            0xe0af68ff
        } else {
            0xb87a1cff
        })
        .into();
        c.danger = rgba(if mode.is_dark() {
            0xb5384cff
        } else {
            0xc6384fff
        })
        .into();
    });
}

fn main() {
    let path_arg = std::env::args_os().nth(1).map(PathBuf::from);
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        gpui_kit::init(cx);
        // Bundled so the app looks the same without the font installed.
        cx.text_system()
            .add_fonts(vec![
                include_bytes!("../assets/fonts/OpenMonoNerd-Regular.ttf")
                    .as_slice()
                    .into(),
                include_bytes!("../assets/fonts/OpenMonoNerd-Medium.ttf")
                    .as_slice()
                    .into(),
                include_bytes!("../assets/fonts/OpenMonoNerd-SemiBold.ttf")
                    .as_slice()
                    .into(),
            ])
            .expect("bundled fonts load");
        cx.set_quit_mode(QuitMode::LastWindowClosed);
        let system = match cx.window_appearance() {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
            _ => ThemeMode::Light,
        };
        apply_theme(system, cx);
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-o", OpenFolder, None),
            KeyBinding::new("cmd-s", Save, None),
            KeyBinding::new("cmd-w", CloseTab, None),
            KeyBinding::new("cmd-shift-]", NextTab, None),
            KeyBinding::new("cmd-shift-[", PrevTab, None),
            KeyBinding::new("ctrl-tab", NextTab, None),
            KeyBinding::new("ctrl-shift-tab", PrevTab, None),
            KeyBinding::new("cmd-shift-l", ToggleTheme, None),
            KeyBinding::new("cmd-shift-v", TogglePreview, None),
            // Bound after gpui_kit::init so it wins over the editor's ⌘F search; non-JSON/YAML propagates to search.
            KeyBinding::new("cmd-f", Format, Some("Input")),
        ]);
        cx.set_menus([Menu::new("Slate").items([
            MenuItem::action("Open Folder…", OpenFolder),
            MenuItem::action("Save", Save),
            MenuItem::action("Format", Format),
            MenuItem::action("Close Tab", CloseTab),
            MenuItem::action("Next Tab", NextTab),
            MenuItem::action("Previous Tab", PrevTab),
            MenuItem::action("Toggle Markdown Preview", TogglePreview),
            MenuItem::action("Toggle Light/Dark", ToggleTheme),
            MenuItem::separator(),
            MenuItem::action("Quit Slate", Quit),
        ])]);
        cx.activate(true);

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1200.), px(750.)),
                cx,
            ))),
            window_min_size: Some(size(px(560.), px(360.))),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            let view = cx.new(|cx| Workspace::new(path_arg, window, cx));
            view.update(cx, |this, cx| this.watch_files(window, cx));
            let focus = view.read(cx).focus.clone();
            window.focus(&focus, cx);
            let weak = view.downgrade();
            window.on_window_should_close(cx, move |window, cx| {
                // Close only when clean, or after the user confirms discarding.
                weak.update(cx, |this, cx| {
                    if !this.any_dirty() {
                        return true;
                    }
                    this.guard(
                        true,
                        window,
                        cx,
                        Box::new(|_, window, _| window.remove_window()),
                    );
                    false
                })
                .unwrap_or(true)
            });
            view
        })
        .detach_and_log_err(cx);
    });
}
