## Why

Switching files currently forces a choice between losing edits and staying put. Saving a buffer in memory lets the user keep work across file switches while Slate stays read-only on disk.

## What Changes

- Add a Save to Memory action (⌘S and the Slate menu) that stores the current buffer per file path, in memory only.
- Reopening a memory-saved file shows the saved text instead of the disk contents.
- Switching files no longer prompts after a save. Closing the folder, the window or the app prompts while memory saves exist, because they are lost then.
- The status bar shows modified, saved in memory or unchanged.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `editor-workspace`: memory saves and when discarding them requires confirmation.

## Impact

`src/main.rs` and `src/state.rs`. Still no write path to disk, no persistence across launches. Memory grows with the total size of saved buffers.
