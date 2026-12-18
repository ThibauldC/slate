## Why

Edits are useful only if they can be kept. The POC proved browsing and editing; saving the open file back to disk makes Slate usable as a daily editor.

## What Changes

- Add a Save action (⌘S and the Slate menu) that writes the current buffer to its file.
- Write atomically: a sibling temp file with the original permissions, then rename. A failed save leaves the original intact and shows an error.
- Clear the modified state after a successful save unless the user typed during it.
- Status bar shows modified, saving or saved. Discard prompts suggest saving first.
- **BREAKING (design):** Slate is no longer read-only on disk. Files change only on an explicit save; no autosave.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `editor-workspace`: In-memory editing becomes editing with explicit save to disk.

## Impact

`src/fs.rs` gains the only write path; `src/main.rs` wires the action. Saving never creates, deletes or renames user files other than replacing the saved file. Symlinks and special files are not saved.
