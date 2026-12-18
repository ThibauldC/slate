extern crate gpui_kit as gpui;
use gpui_kit::component::input::{Editor, EditorState};
use gpui_kit::*;

struct App { editor: Entity<EditorState> }

impl Render for App {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(Editor::new(&self.editor))
    }
}

fn main() {
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(|cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let editor = cx.new(|cx| EditorState::new(window, cx).line_number(true).default_value("hello"));
            cx.new(|_| App { editor })
        }).detach_and_log_err(cx);
    });
}
