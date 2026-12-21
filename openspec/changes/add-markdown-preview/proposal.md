## Why

Markdown files are easier to review rendered. gpui-kit's `TextView::markdown` already builds with the current dependencies.

## What Changes

- Markdown tabs (`.md`/`.markdown`) toggle between Edit and Preview with ⌘⇧V, the Slate menu or an eye button on the tab.
- The preview renders the live buffer, including unsaved edits; each tab keeps its own mode.
- `http(s)` links open in the browser, relative `.md` links open in a tab, relative images resolve against the file's directory.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `editor-workspace`: markdown tabs gain a rendered preview.

## Impact

`src/state.rs` (`is_markdown`), `src/main.rs` (`preview` flag, action, rendering), README. No new dependency. Out of scope: split view, HTML/MDX, export, parse caching.
