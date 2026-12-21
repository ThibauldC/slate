## Why

Plain text makes SQL, YAML and Rust hard to scan. The editor component already ships tree-sitter highlighting; Slate only has to compile the grammars in and name each file's language.

## What Changes

- Enable the gpui-kit `tree-sitter-*` features for SQL, Rust, Python, YAML, Markdown and TOML (JSON comes with them).
- Pick the language from the file extension when a tab opens (case-insensitive); unknown extensions stay plain text.
- Highlight colours follow light/dark mode through the existing theme switch.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `editor-workspace`: the editor highlights known languages instead of showing only plain text.

## Impact

`Cargo.toml` (features), `src/state.rs` (`language_for`), `src/main.rs` (one line in `add_tab`). Release binary grows from about 33 MB to 50 MB. No language picker, content/shebang detection, custom highlight themes or extra grammars.
