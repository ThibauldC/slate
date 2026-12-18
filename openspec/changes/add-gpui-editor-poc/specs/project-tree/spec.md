## ADDED Requirements

### Requirement: Select a real project root
The app SHALL accept an optional directory argument and offer an Open Folder action using the native macOS picker.

#### Scenario: Launch with a directory
- **WHEN** the app starts with a valid directory containing spaces in its path
- **THEN** the sidebar shows that directory's actual immediate entries

#### Scenario: Choose a folder
- **WHEN** the user launches without arguments and selects a folder through Open Folder
- **THEN** the empty workspace displays that folder's tree

#### Scenario: Cancel or fail
- **WHEN** the picker is cancelled or the requested root is invalid
- **THEN** the existing workspace remains intact and invalid roots produce a readable error

### Requirement: Navigate lazily
The tree SHALL load directories on demand off the UI thread, sort directories before files alphabetically within each group, and omit symlinks and special files.

#### Scenario: Expand and collapse
- **WHEN** the user expands a directory and then collapses it
- **THEN** its immediate children appear and then disappear without reading unopened descendants

#### Scenario: Unreadable directory
- **WHEN** a listed folder disappears or becomes inaccessible before expansion
- **THEN** an error appears and other branches remain usable

#### Scenario: Open a nested file
- **WHEN** the user clicks one of two same-named files in different directories
- **THEN** the editor receives the selected file's exact path
