## MODIFIED Requirements

### Requirement: Resizable editor workspace
The app SHALL show one macOS window with a resizable file tree, a tab bar and one GPUI Kit Editor per open tab with line numbers, monospaced plain text and no syntax highlighting. It SHALL start in the system light or dark appearance and let the user toggle between them.

#### Scenario: Resize while editing
- **WHEN** the user drags the divider with an edited SQL file open
- **THEN** both panes remain usable and the buffer, selection and scroll position survive the resize

#### Scenario: Toggle appearance
- **WHEN** the user toggles light/dark mode with an edited file open
- **THEN** the whole window switches palette and the buffer, selection and modification state are unchanged

### Requirement: Load actual file contents
The editor SHALL read regular UTF-8 files asynchronously, display the relative path and prevent failed or stale loads from opening or replacing tabs.

#### Scenario: Open text
- **WHEN** the user selects a UTF-8 file including an empty file
- **THEN** its actual text appears in a new active tab with fresh undo history and focus ready for typing

#### Scenario: Reject unsupported input
- **WHEN** a file is unreadable, missing, contains NUL bytes or has invalid UTF-8
- **THEN** the app reports the problem, opens no tab and keeps the open tabs intact

#### Scenario: Rapid selection
- **WHEN** file A finishes loading after a later selection of file B
- **THEN** only B is opened and active after both loads complete

## ADDED Requirements

### Requirement: Tabs
The app SHALL keep each opened file in its own tab with its own text, undo history, selection, scroll position and modified state. Opening an already open file SHALL activate its tab instead of reading it again.

#### Scenario: Switch tabs keeps edits
- **WHEN** the user edits file A, opens file B and returns to A by clicking its tab or the tree
- **THEN** no prompt appears and A shows its edits, undo history and modified indicator

#### Scenario: Keyboard switching
- **WHEN** several tabs are open and the user presses ⌘⇧] or Ctrl-Tab (⌘⇧[ or Ctrl-Shift-Tab)
- **THEN** the next (previous) tab becomes active, wrapping at the ends, and the tree selects its file

#### Scenario: Close a clean tab
- **WHEN** the user closes an unmodified tab with its close button or ⌘W
- **THEN** it closes without a prompt and its right neighbour (or the new last tab) becomes active; closing the last tab shows the empty state

#### Scenario: Close a modified tab
- **WHEN** the user closes a modified tab
- **THEN** a discard prompt appears; Cancel keeps the tab and its edits, Discard closes it without writing the file

#### Scenario: Leave with modified tabs
- **WHEN** any tab is modified and the user opens another folder, closes the window or quits
- **THEN** one discard prompt appears and Cancel keeps every tab intact
