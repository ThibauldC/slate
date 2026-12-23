# Slate (GPUI editor POC)

Resizable project tree + tabbed editor with syntax highlighting. Slate writes a file only when you save it (⌘S).

## Prerequisites
macOS on Apple Silicon, Rust stable (tested 1.100.1). The build succeeded without the Metal compiler (`xcrun metal` absent), via GPUI runtime shaders.

## Run
```
cargo run --release -- "/path/to/my repo"   # folder argument
cargo run --release -- path/to/file.json    # file argument: opens it, sidebar shows its folder
cargo run --release                         # then Open Folder (⌘O or sidebar button)
```
Files open in tabs: ⌘W closes, ⌘⇧] / ⌘⇧[ or Ctrl-Tab switch.
⌘S saves the active tab to disk (atomic replace, permissions kept). No autosave.
A file changed by another process reloads in its tab within about a second. Tabs with unsaved edits are left alone, and ⌘S there overwrites the external change.
⌘⇧V (Slate menu, or the eye on the tab) toggles Edit/Preview on `.md`/`.markdown` tabs; the preview shows unsaved text and never writes.
Light/dark follows macOS at launch; toggle with ⌘⇧L, the Slate menu or the sidebar button.
UI and editor use the bundled OpenMono Nerd font (`assets/fonts`, SIL OFL).
Binary: `target/release/slate`.

## Package for macOS
Run `./package.sh` to build `target/release/Slate.app` and `target/release/Slate.dmg`. Drag the app into Applications, open it, then right-click its Dock icon and choose Options → Keep in Dock. The app is unsigned.

## `slate` command
With Slate.app in Applications, link the launcher into a directory on your `PATH`:
```
ln -s "$PWD/bin/slate" ~/.local/bin/slate
slate .              # folder
slate manifest.json  # file
```
Each call opens a new Slate instance.

## Test locally with a release build
```
cargo build --release
# disposable fixture so your real repo is never touched
mkdir -p "/tmp/slate fx/models/staging" "/tmp/slate fx/models/marts"
echo "select 1" > "/tmp/slate fx/models/staging/orders.sql"
echo "select 2" > "/tmp/slate fx/models/marts/orders.sql"
find "/tmp/slate fx" -type f -exec shasum -a 256 {} + > /tmp/before.sha
target/release/slate "/tmp/slate fx"        # run the binary directly
```
Walk through the manual scenarios below, then verify nothing was written:
```
shasum -a 256 -c /tmp/before.sha            # OK for every file you did not save
```
Optionally test on a real repo: `target/release/slate "/path/to/my repo"` (files change only if you press ⌘S).
Measure with Activity Monitor (memory, CPU after 30 s idle) and `ls -l target/release/slate` (binary size).

## Dependencies (exact pins, Cargo.lock committed)
- `gpui-kit =1.0.0` (default features off; `gpui-pre`, `component`, `assets`). It re-exports `gpui 0.3.0`; there is a single GPUI copy (`cargo tree -d` shows no gpui duplicates).
- Tree-sitter grammars via gpui-kit features: SQL, Rust, Python, YAML, Markdown, TOML (JSON included). The language comes from the file extension (`state::language_for`); others open as plain text. Adding a language means enabling its `tree-sitter-*` feature and mapping its extension.

## Checks
`cargo fmt --check && cargo check && cargo test && cargo build --release`

## Manual scenarios (disposable fixture, not a real repo)
1. Launch with a path containing spaces; sidebar lists immediate entries only.
2. Expand/collapse nested dirs; two same-named files in different dirs open the right one.
3. Click a SQL file, type, ⌘Z/⇧⌘Z, ⌘C/⌘V; tab shows "●", status bar "● modified — ⌘S to save".
4. Drag the divider with an edited file; text, selection, scroll survive.
5. With edits, close the tab (⌘W) / Open Folder / ⌘Q / close window: Discard/Cancel prompt; Cancel keeps everything. Clicking another file opens a new tab, no prompt.
6. Open binary (NUL), invalid-UTF-8, deleted, unreadable files: red notice, no tab opened, open tabs kept.
7. Cancel the folder picker; open an invalid path (`cargo run -- /nope`): the workspace is untouched / readable error.
8. With an edited file, toggle ⌘⇧L: palette switches, text and modified state kept.
9. Edit a file, ⌘S: status "saved", file on disk updated. Make a file read-only (`chmod a-w`), edit, ⌘S: red error, buffer stays modified.
10. Open three files, edit two, switch with ⌘⇧]/⌘⇧[ and clicks: each keeps its text, undo and ●; reopening from the tree activates the existing tab. Close the middle tab: right neighbour activates.
11. Open `.sql`, `.yml`, `.rs` and `.txt` files: the first three are highlighted, `.txt` is plain. Type an unclosed `'` in SQL: colours update live; ⌘Z restores them. Toggle ⌘⇧L: highlight colours switch too.
12. Compare `find . -type f -exec shasum -a 256 {} +` before and after: only files you saved changed.
13. Open a `.md` file, type, ⌘⇧V: preview shows the unsaved text, status bar `PREVIEW · MD`. Switch tabs and back: mode kept per tab. `.sql` tabs have no eye and ignore ⌘⇧V. Click an `https` link (browser) and a relative `.md` link (opens a tab); relative images render. Run `shasum -a 256 -c /tmp/before.sha`: nothing written.
14. Open a file, change it from a terminal (`echo "select 3" > …`): the tab updates within about a second and stays "saved". Type in the tab, change the file again: your edits stay.
