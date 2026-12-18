## ADDED Requirements

### Requirement: Resizable editor workspace
The app SHALL show one macOS window with a resizable file tree and a single GPUI Kit Editor with line numbers, monospaced plain text and no syntax highlighting. It SHALL start in the system light or dark appearance and let the user toggle between them.

#### Scenario: Resize while editing
- **WHEN** the user drags the divider with an edited SQL file open
- **THEN** both panes remain usable and the buffer, selection and scroll position survive the resize

#### Scenario: Toggle appearance
- **WHEN** the user toggles light/dark mode with an edited file open
- **THEN** the whole window switches palette and the buffer, selection and modification state are unchanged

### Requirement: Load actual file contents
The editor SHALL read regular UTF-8 files asynchronously, display the relative path and prevent failed or stale loads from replacing valid content.

#### Scenario: Open text
- **WHEN** the user selects a UTF-8 file including an empty file
- **THEN** its actual text appears with fresh undo history and focus ready for typing

#### Scenario: Reject unsupported input
- **WHEN** a file is unreadable, missing, contains NUL bytes or has invalid UTF-8
- **THEN** the app reports the problem and keeps the previous buffer and path intact

#### Scenario: Rapid selection
- **WHEN** file A finishes loading after a later selection of file B
- **THEN** only B is displayed after both loads complete

### Requirement: In-memory editing
The app SHALL support typing, selection, clipboard operations, undo and redo without writing project files. It SHALL show that edits are temporary and require confirmation before discarding modified text.

#### Scenario: Edit and undo
- **WHEN** the user types, copies, pastes, undoes and redoes
- **THEN** the editor reflects the actions and shows a modification indicator while the disk contents remain unchanged

#### Scenario: Cancel replacement
- **WHEN** the user cancels a discard prompt on file switch, folder switch, window close or quit
- **THEN** the current workspace and edits remain available

#### Scenario: Confirm discard
- **WHEN** the user confirms discard and another file loads successfully
- **THEN** the new file appears and the previous file's disk contents remain unchanged
