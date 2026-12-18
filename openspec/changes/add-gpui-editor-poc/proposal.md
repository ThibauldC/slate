## Why

Decide whether GPUI and GPUI Kit feel responsive enough for a lightweight personal Mac editor while browsing a real repository. A fixture alone cannot demonstrate directory latency or actual file loading.

## What Changes

- Build one macOS window with a resizable project tree and a single editable plain-text buffer.
- Open a real folder and read files on demand. Keep edits in memory with a visible warning.
- Measure release performance before expanding scope.

## Capabilities

### New Capabilities

- `project-tree`: Select a local root, navigate directories and request real files.
- `editor-workspace`: Display and edit one file safely in a resizable workspace.

### Modified Capabilities

None.

## Impact

New Rust application and locked dependencies. The running editor has read-only access by design to project contents. No migration or external service is required.
