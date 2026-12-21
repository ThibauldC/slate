## MODIFIED Requirements

### Requirement: Resizable editor workspace
The app SHALL show one macOS window with a resizable file tree, a tab bar and one GPUI Kit Editor per open tab with line numbers, a monospaced font and syntax highlighting for supported languages. It SHALL start in the system light or dark appearance and let the user toggle between them.

#### Scenario: Resize while editing
- **WHEN** the user drags the divider with an edited SQL file open
- **THEN** both panes remain usable and the buffer, selection and scroll position survive the resize

#### Scenario: Toggle appearance
- **WHEN** the user toggles light/dark mode with an edited file open
- **THEN** the whole window, including highlight colours, switches palette and the buffer, selection and modification state are unchanged

## ADDED Requirements

### Requirement: Syntax highlighting
The editor SHALL highlight a file by its extension, case-insensitively: `.sql` as SQL, `.rs` as Rust, `.py`/`.pyi` as Python, `.yml`/`.yaml` as YAML, `.md`/`.markdown` as Markdown, `.toml` as TOML and `.json`/`.jsonc` as JSON. Any other file SHALL show as plain text.

#### Scenario: Highlight a known language
- **WHEN** the user opens `models/orders.sql`
- **THEN** keywords, strings, comments and numbers are shown in distinct colours

#### Scenario: Highlighting follows edits
- **WHEN** the user types in a highlighted file, e.g. opens a string or comment
- **THEN** highlighting updates without blocking typing, and undo restores both text and colours

#### Scenario: Unknown extension
- **WHEN** the user opens a file with an unsupported or no extension (e.g. `Makefile`, `notes.txt`)
- **THEN** it opens as plain text with no error
