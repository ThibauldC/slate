//! Slate: GPUI editor proof of concept. Read-only on disk; edits live in memory only.
extern crate gpui_kit as gpui;
mod fs;
mod state;

use gpui_kit::assets::Assets;
use gpui_kit::component::{
    ActiveTheme, IconName, Sizable, Theme, ThemeMode,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Editor, EditorState, InputEvent},
    list::ListItem,
    resizable::{h_resizable, resizable_panel},
    status_bar::StatusBar,
    tree::{TreeEvent, TreeItem, TreeState, tree},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use state::{Generation, Node, Tree, needs_prompt, would_lose};
use std::collections::HashMap;
use std::path::PathBuf;

actions!(slate, [Quit, OpenFolder, ToggleTheme, Save]);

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

struct Workspace {
    root: Option<PathBuf>,
    model: Tree,
    tree_state: Entity<TreeState>,
    editor: Entity<EditorState>,
    /// Path of the file shown in the editor.
    current: Option<PathBuf>,
    notice: Option<String>,
    dirty: bool,
    /// Buffers saved with ⌘S. Memory only: reopening a file shows this instead of disk.
    saved: HashMap<PathBuf, String>,
    /// Edits since the last load; lets a pending load notice typing after a discard answer.
    edits: u64,
    root_gen: Generation,
    file_gen: Generation,
    prompting: bool,
    _subs: Vec<Subscription>,
}

type Then = Box<dyn FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

impl Workspace {
    fn new(root_arg: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| {
            // No language is set: plain text, no highlighting (grammars are not compiled in).
            EditorState::new(window, cx)
                .line_number(true)
                .indent_guides(false)
                .soft_wrap(false)
        });
        let tree_state = cx.new(|cx| TreeState::new(cx));
        let _subs = vec![
            cx.subscribe(&editor, |this, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.edits += 1;
                    this.dirty = true;
                    cx.notify();
                }
            }),
            cx.subscribe(&tree_state, |this, _, ev: &TreeEvent, cx| {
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
            }),
        ];
        let mut this = Self {
            root: None,
            model: Tree::default(),
            tree_state,
            editor,
            current: None,
            notice: None,
            dirty: false,
            saved: HashMap::new(),
            edits: 0,
            root_gen: Generation::default(),
            file_gen: Generation::default(),
            prompting: false,
            _subs,
        };
        if let Some(p) = root_arg {
            this.set_root(p, cx);
        }
        this
    }

    /// Run `then` now, or after the user agrees to discard what it would lose.
    /// `leaving` means the whole workspace goes away (folder switch, close, quit),
    /// taking memory-saved buffers with it.
    fn guard(&mut self, leaving: bool, window: &mut Window, cx: &mut Context<Self>, then: Then) {
        if !would_lose(self.dirty, !self.saved.is_empty(), leaving) {
            return then(self, window, cx);
        }
        if self.prompting {
            return;
        }
        self.prompting = true;
        let (title, detail) = if self.dirty {
            (
                "Discard unsaved edits?",
                "Save with ⌘S to keep them in memory. Slate never writes your files.",
            )
        } else {
            (
                "Discard files saved in memory?",
                "Memory saves are lost when the folder closes. Slate never writes your files.",
            )
        };
        let rx = window.prompt(
            PromptLevel::Warning,
            title,
            Some(detail),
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
                    true,
                    window,
                    cx,
                    Box::new(move |this, window, cx| this.switch_root(path, window, cx)),
                );
            })
            .ok();
        })
        .detach();
    }

    fn switch_root(&mut self, path: PathBuf, _: &mut Window, cx: &mut Context<Self>) {
        self.set_root(path, cx);
    }

    /// Validate by listing the root off-thread; only a successful, current result replaces the workspace.
    fn set_root(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let path = std::path::absolute(&path).unwrap_or(path);
        let g = self.root_gen.bump();
        cx.spawn(async move |this, cx| {
            let p = path.clone();
            let listing = cx
                .background_executor()
                .spawn(async move { fs::list_dir(&p) })
                .await;
            this.update(cx, |this, cx| {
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
                        this.current = None;
                        this.dirty = false;
                        this.saved.clear();
                        this.notice = None;
                        this.refresh_tree(cx);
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
        let current = self.current.clone();
        let selected = current.and_then(|p| self.model.id_of_path(&p));
        self.tree_state.update(cx, |t, cx| {
            t.set_items(items, cx);
            if let Some(ix) = selected.and_then(|id| t.index_of(&id.to_string().into())) {
                t.set_selected_index(Some(ix), cx);
            }
        });
    }

    fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.current.as_ref() == Some(&path) {
            return;
        }
        let was_dirty = self.dirty;
        let edits = self.edits;
        self.guard(
            false,
            window,
            cx,
            Box::new(move |this, window, cx| {
                this.begin_load(path, was_dirty.then_some(edits), window, cx)
            }),
        );
    }

    fn begin_load(
        &mut self,
        path: PathBuf,
        confirmed: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let g = self.file_gen.bump();
        let memory = self.saved.get(&path).cloned();
        cx.spawn_in(window, async move |this, cx| {
            let p = path.clone();
            let text = match memory {
                Some(text) => Ok(text),
                None => {
                    cx.background_executor()
                        .spawn(async move { fs::read_text(&p) })
                        .await
                }
            };
            this.update_in(cx, |this, window, cx| {
                if !this.file_gen.is_current(g) {
                    return; // a later selection superseded this one
                }
                match text {
                    Err(e) => {
                        this.notice = Some(format!("Cannot open {}: {e}", this.display(&path)));
                        cx.notify();
                    }
                    Ok(text) if needs_prompt(this.dirty, this.edits, confirmed) => {
                        // The user typed while the file was loading.
                        this.guard(
                            false,
                            window,
                            cx,
                            Box::new(move |this, window, cx| this.apply(g, path, text, window, cx)),
                        );
                    }
                    Ok(text) => this.apply(g, path, text, window, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    fn apply(
        &mut self,
        g: u64,
        path: PathBuf,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.file_gen.is_current(g) {
            return;
        }
        self.editor.update(cx, |e, cx| {
            e.set_value(text, window, cx); // clears undo history, emits no Change
            e.focus(window, cx);
        });
        self.current = Some(path);
        self.dirty = false;
        self.edits = 0;
        self.notice = None;
        self.refresh_tree(cx);
        cx.notify();
    }

    /// Keep the buffer in memory for this file. Undo history is kept; disk is never touched.
    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.current.clone() else {
            return;
        };
        let text = self.editor.read(cx).value().to_string();
        self.saved.insert(path, text);
        self.dirty = false;
        self.edits = 0;
        cx.notify();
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
        let Some(current) = &self.current else {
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
        let name = current
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (icon, color) = glyph(&name, false, false, cx);
        let rel = self.display(current);
        let dir = std::path::Path::new(&rel)
            .parent()
            .map(|p| p.display().to_string())
            .filter(|p| !p.is_empty());
        let header = h_flex()
            .h(px(34.))
            .px_3()
            .gap_2()
            .items_center()
            .text_xs()
            .bg(cx.theme().sidebar)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().text_color(color).child(icon))
            .child(div().text_color(cx.theme().foreground).child(name))
            .when(self.dirty, |h| {
                h.child(div().text_color(cx.theme().warning).child("●"))
            })
            .when_some(dir, |h, d| {
                h.child(
                    div()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_color(cx.theme().muted_foreground)
                        .child(d),
                )
            });
        let status = StatusBar::new()
            .left(if self.dirty {
                "● modified — ⌘S to save in memory"
            } else if self.saved.contains_key(current) {
                "saved in memory"
            } else {
                "unchanged"
            })
            .right("read-only on disk")
            .right(
                current
                    .extension()
                    .map(|e| e.to_string_lossy().to_uppercase())
                    .unwrap_or_else(|| "TEXT".into()),
            );
        v_flex()
            .size_full()
            .child(header)
            .child(
                Editor::new(&self.editor)
                    .bordered(false)
                    .p_0()
                    .h(relative(1.))
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(cx.theme().mono_font_size),
            )
            .child(status)
            .into_any_element()
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut col = v_flex()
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
        col = col.on_action(cx.listener(|this, _: &Save, _, cx| this.save(cx)));
        col = col.on_action(cx.listener(|this, _: &Quit, window, cx| {
            this.guard(true, window, cx, Box::new(|_, _, cx| cx.quit()));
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
    let root_arg = std::env::args_os().nth(1).map(PathBuf::from);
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
            KeyBinding::new("cmd-shift-l", ToggleTheme, None),
        ]);
        cx.set_menus([Menu::new("Slate").items([
            MenuItem::action("Open Folder…", OpenFolder),
            MenuItem::action("Save to Memory", Save),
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
            let view = cx.new(|cx| Workspace::new(root_arg, window, cx));
            let weak = view.downgrade();
            window.on_window_should_close(cx, move |window, cx| {
                // Close only when clean, or after the user confirms discarding.
                weak.update(cx, |this, cx| {
                    if !would_lose(this.dirty, !this.saved.is_empty(), true) {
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
