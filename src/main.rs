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
    tree::{TreeEvent, TreeItem, TreeState, tree},
    v_flex,
};
use gpui_kit::*;
use state::{Generation, Node, Tree, needs_prompt};
use std::path::PathBuf;

actions!(slate, [Quit, OpenFolder]);

const FONT: &str = "OpenMono Nerd";

struct Workspace {
    root: Option<PathBuf>,
    model: Tree,
    tree_state: Entity<TreeState>,
    editor: Entity<EditorState>,
    /// Path of the file shown in the editor.
    current: Option<PathBuf>,
    notice: Option<String>,
    dirty: bool,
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

    /// Run `then` now, or after the user agrees to discard unsaved edits.
    fn guard(&mut self, window: &mut Window, cx: &mut Context<Self>, then: Then) {
        if !self.dirty {
            return then(self, window, cx);
        }
        if self.prompting {
            return;
        }
        self.prompting = true;
        let rx = window.prompt(
            PromptLevel::Warning,
            "Discard unsaved edits?",
            Some("Edits are kept in memory only. Slate never writes your files."),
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
                    Ok(text) if needs_prompt(this.dirty, this.edits, confirmed) => {
                        // The user typed while the file was loading.
                        this.guard(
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
                let icon = if !entry.is_folder() {
                    IconName::File
                } else if entry.is_expanded() {
                    IconName::FolderOpen
                } else {
                    IconName::Folder
                };
                let is_file = !entry.is_folder();
                let view = view.clone();
                view.update(cx, |_, cx| {
                    ListItem::new(ix)
                        .w_full()
                        .py_0p5()
                        .pl(px(8.) + px(14.) * entry.depth())
                        .child(h_flex().gap_2().child(icon).child(item.label.clone()))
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
            .text_sm()
            .flex_1()
            .into_any_element()
        } else {
            div()
                .p_3()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Open a folder to browse it.")
                .into_any_element()
        };
        v_flex()
            .size_full()
            .bg(cx.theme().sidebar)
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .gap_2()
                    .justify_between()
                    .items_center()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(root_name),
                    )
                    .child(
                        Button::new("open-folder")
                            .label("Open Folder")
                            .small()
                            .ghost()
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_folder(window, cx)),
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
                .gap_2()
                .text_color(cx.theme().muted_foreground)
                .child("Select a file in the sidebar to view and edit it.")
                .child(
                    div()
                        .text_xs()
                        .child("Edits stay in memory; files on disk are never written."),
                )
                .into_any_element();
        };
        let mut header = h_flex()
            .px_3()
            .py_1()
            .gap_3()
            .items_center()
            .text_xs()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(self.display(current)),
            );
        if self.dirty {
            header = header.child(div().text_color(cx.theme().warning).child("● modified"));
        }
        header = header.child(
            div()
                .ml_auto()
                .flex_none()
                .text_color(cx.theme().muted_foreground)
                .child("In-memory only — never saved to disk"),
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
        col = col.on_action(cx.listener(|this, _: &Quit, window, cx| {
            this.guard(window, cx, Box::new(|_, _, cx| cx.quit()));
        }));
        if let Some(n) = &self.notice {
            col = col.child(
                div()
                    .px_3()
                    .py_1()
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
                        .size(px(240.))
                        .size_range(px(140.)..px(600.))
                        .child(self.sidebar(cx)),
                )
                .child(resizable_panel().child(self.main_pane(cx))),
        )
    }
}

fn main() {
    let root_arg = std::env::args_os().nth(1).map(PathBuf::from);
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        gpui_kit::init(cx);
        // Bundled so the app looks the same without the font installed.
        cx.text_system()
            .add_fonts(vec![
                include_bytes!("../assets/fonts/OpenMonoNerd-Regular.ttf").as_slice().into(),
                include_bytes!("../assets/fonts/OpenMonoNerd-Medium.ttf").as_slice().into(),
                include_bytes!("../assets/fonts/OpenMonoNerd-SemiBold.ttf").as_slice().into(),
            ])
            .expect("bundled fonts load");
        cx.set_quit_mode(QuitMode::LastWindowClosed);
        Theme::change(ThemeMode::Dark, None, cx);
        Theme::update(cx, |t| {
            t.font_family = FONT.into();
            t.mono_font_family = FONT.into();
            t.colors.background = rgb(0x1e1f22).into();
            t.colors.sidebar = rgb(0x25262a).into();
            t.colors.selection = rgba(0x8b5cf666).into();
            t.colors.list_active = rgba(0x8b5cf633).into();
            t.colors.border = rgb(0x34353a).into();
        });
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-o", OpenFolder, None),
        ]);
        cx.set_menus([Menu::new("Slate").items([
            MenuItem::action("Open Folder…", OpenFolder),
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
                    if !this.dirty {
                        return true;
                    }
                    this.guard(window, cx, Box::new(|_, window, _| window.remove_window()));
                    false
                })
                .unwrap_or(true)
            });
            view
        })
        .detach_and_log_err(cx);
    });
}
