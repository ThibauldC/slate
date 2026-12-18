## Why

One buffer forces a save-or-discard decision on every file switch. Tabs let the user keep several files open, edit them side by side in time and save each one when ready.

## What Changes

- Opening a file from the tree adds a tab, or activates the existing tab for that path.
- Each tab owns its editor: text, undo history, selection, scroll and modified state survive switching.
- Close a tab with its close button or ⌘W; a modified tab asks first. Switch with a click, ⌘⇧] / ⌘⇧[ or Ctrl-Tab / Ctrl-Shift-Tab.
- ⌘S saves the active tab. Folder switch, window close and quit ask once if any tab is modified.
- The tab bar replaces the single file header; the status bar shows the relative path.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `editor-workspace`: one buffer becomes a set of tabs; file switching no longer discards edits.

## Impact

`src/main.rs` and `src/state.rs`. Memory grows with the number and size of open tabs. No tab persistence, reordering, pinning, preview tabs or split panes.
