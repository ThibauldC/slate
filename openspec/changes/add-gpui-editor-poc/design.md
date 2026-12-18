## Context

The decision is whether to keep this stack for a personal Apple Silicon editor. A real repository is the test input. The first run should require only a local Rust/macOS build environment and the dependencies documented in README.

## Goals / Non-Goals

Prove real navigation, basic editing and responsive resizing. Defer saving, tabs, file operations, search, syntax highlighting, LSP, Git, terminal, AI, SQL execution, indexing, watchers, custom themes and preferences (including persisting the light/dark choice).

## Decisions

- Use one Cargo crate. Keep workspace state, filesystem helpers and editor integration separate. Prefer existing GPUI Kit controls. Disable optional language grammars where feasible and select plain text explicitly. Document unavoidable dependencies.
- Use a muted slate-blue palette in dark and light variants, starting from the system appearance and toggled with ⌘⇧L, the menu or a sidebar button. Bundle OpenMono Nerd (Regular, Medium, SemiBold; OFL) for all UI and editor text so file-type glyphs render without an installed font; this adds about 10 MB to the binary. Use a compact 12 px tree with file-type icons. Start the sidebar near 260 logical pixels. Keep both panes usable at the minimum window width. Use one compact file header and a status bar with the in-memory editing warning.
- Use native folder selection. Store PathBuf identities, never reconstruct paths from display labels. Load one directory level per request on a background executor. Show hidden files. Skip symlinks and special files. No recursive preload or persistent cache.
- Load UTF-8 bytes off the UI thread, treating NUL or invalid UTF-8 as unsupported. Track root and request generations so stale completions cannot replace a newer selection. Keep the current buffer until the replacement succeeds. Use the editor's own undo history. Track modifications since load, ignoring initial population.
- Use a discard/cancel confirmation for modified buffers. Recheck if the user types during a pending load. No write path, implicit autosave or recovery files.

## Risks / Trade-offs

A single buffer limits switching but keeps memory and implementation cost small. Very large files may stress layout. Record observed limits. Use disposable fixtures for failure testing and never edit a user's repository to create test cases.

## Verification

Run cargo fmt --check, cargo check, cargo test and cargo build --release. Document prerequisites, exact launch commands and the manual scenarios in README. On a Mac, run the built executable directly. Report Mac model, RAM, macOS version, repository size and sample file sizes. Record three launches to first usable tree and three opens of a roughly 1 MiB UTF-8 file to first visible text. Give raw timings or medians and describe the timing method. Record Activity Monitor memory and idle CPU after 30 seconds both before and after opening the file. Report release binary size, typing or scroll lag and resize behavior. These are baseline observations, with no arbitrary pass threshold.
