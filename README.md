# Slate, in Blood

A port of Slate from Rust and GPUI to [Blood](https://github.com/anomalyco/blood): a
resizable project tree and a tabbed editor with syntax highlighting. It writes a file only when you
save it (⌘S).

![Slate editing SQL](docs/editor.png)

## Run

Needs macOS 15+ on Apple Silicon, Clang 16+ and Blood 0.0.19.

```sh
blood build -o build/slate
build/slate path/to/folder      # or a file: opens it, with its folder in the sidebar
```

Run it from this folder or keep `assets/` beside `build/`: the fonts are read from there.
`./package.sh` makes `build/Slate Blood.app` and a DMG with the fonts inside. The app is unsigned.
With it in Applications, `ln -s "$PWD/bin/slate-blood" ~/.local/bin/` gives you a command.

## Keys

| Key | Does |
|---|---|
| ⌘O | Open a folder |
| ⌘S | Save: atomic, keeps permissions |
| ⌘W, ⌘⇧W | Close the tab, close the window |
| ⌘⇧] ⌘⇧[, ⌃Tab ⌃⇧Tab | Switch tabs |
| ⌘F | Format JSON and YAML; find in other files |
| ⌘G ⌘⇧G | Next and previous match |
| ⌘⇧V | Markdown preview |
| ⌘⇧L | Light or dark |

A file changed by another program reloads within about a second, unless its tab has unsaved edits.

## Differences from the Rust version

- The macOS menu bar has Blood's standard menus; Slate's own commands are keys and buttons only.
- Find has no replace.
- Previews show local images, not remote ones.
- YAML formatting only re-indents. It refuses a file rather than change its meaning or lose a comment.
- Highlighting comes from Blood's `syntax` package, plus small YAML, TOML and Markdown lexers here.
- Files are read and written on the UI thread, so a slow network disk can stall the window.

## Code

| File | Holds |
|---|---|
| `src/main.blood` | Window, fonts, clipboard, dialogs |
| `src/state.blood` | The workspace and what each message does to it |
| `src/view.blood`, `theme.blood` | Drawing and colours |
| `src/buffer.blood` | Text, caret, selection, undo, search |
| `src/highlight.blood`, `format.blood`, `preview.blood` | Languages |
| `src/files.blood`, `tree.blood` | Disk and the project tree |

```sh
blood check && blood test
SLATE_SHOTS=/tmp/shots blood test -k "every screen"   # PNGs of each screen (the folder must exist)
```
