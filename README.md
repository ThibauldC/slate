# Slate (GPUI editor POC)

Resizable project tree + one in-memory plain-text editor. Slate never writes project files.

## Prerequisites
macOS on Apple Silicon, Rust stable (tested 1.100.1), full Xcode (Metal shader compiler; GPUI needs it only if `runtime_shaders` is off — the pinned build uses runtime shaders).

## Run
```
cargo run --release -- "/path/to/my repo"   # folder argument
cargo run --release                         # then Open Folder (⌘O or sidebar button)
```
Binary: `target/release/slate`.

## Dependencies (exact pins, Cargo.lock committed)
- `gpui-kit =1.0.0` (default features off; `gpui-pre`, `component`, `assets`). It re-exports `gpui 0.3.0`; there is a single GPUI copy (`cargo tree -d` shows no gpui duplicates).
- No tree-sitter/syntect features: plain text, no highlighting.

## Checks
`cargo fmt --check && cargo check && cargo test && cargo build --release`

## Manual scenarios (disposable fixture, not a real repo)
1. Launch with a path containing spaces; sidebar lists immediate entries only.
2. Expand/collapse nested dirs; two same-named files in different dirs open the right one.
3. Click a SQL file, type, ⌘Z/⇧⌘Z, ⌘C/⌘V; header shows "● modified".
4. Drag the divider with an edited file; text, selection, scroll survive.
5. With edits, click another file / Open Folder / ⌘Q / close window: Discard/Cancel prompt; Cancel keeps everything.
6. Open binary (NUL), invalid-UTF-8, deleted, unreadable files: red notice, previous buffer kept.
7. Cancel the folder picker; open an invalid path (`cargo run -- /nope`): the workspace is untouched / readable error.
8. Compare `find . -type f -exec shasum -a 256 {} +` before and after.
