## MODIFIED Requirements

### Requirement: In-memory editing
The app SHALL support typing, selection, clipboard operations, undo and redo, and SHALL write the buffer to its file only when the user saves with ⌘S or the menu. It SHALL show unsaved changes and require confirmation before discarding modified text.

#### Scenario: Edit and undo
- **WHEN** the user types, copies, pastes, undoes and redoes without saving
- **THEN** the editor reflects the actions and shows a modification indicator while the disk contents remain unchanged

#### Scenario: Cancel replacement
- **WHEN** the user cancels a discard prompt on file switch, folder switch, window close or quit
- **THEN** the current workspace and edits remain available

#### Scenario: Confirm discard
- **WHEN** the user confirms discard and another file loads successfully
- **THEN** the new file appears and the previous file's disk contents remain unchanged

## ADDED Requirements

### Requirement: Save to disk
Saving SHALL replace the file's contents atomically, keep its permissions and run off the UI thread. It SHALL never create, delete or rename other files, and SHALL refuse symlinks and special files.

#### Scenario: Save
- **WHEN** the user edits a file and presses ⌘S
- **THEN** the file on disk contains the buffer text, the modification indicator clears and undo history is kept

#### Scenario: Switch after save
- **WHEN** the user saves and then opens another file
- **THEN** no discard prompt appears and reopening the first file shows the saved text

#### Scenario: Typing during a save
- **WHEN** the user types while a save is in progress
- **THEN** the buffer stays marked modified after the save completes

#### Scenario: Save fails
- **WHEN** the file was deleted, made read-only or its folder is not writable
- **THEN** an error appears, the buffer stays modified and the original file is unchanged
