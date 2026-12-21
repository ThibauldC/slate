## ADDED Requirements

### Requirement: Markdown preview
Tabs for `.md`/`.markdown` files SHALL toggle between Edit and Preview via ⌘⇧V, the Slate menu or a tab button. The preview SHALL render the current buffer, including unsaved edits, SHALL never write to disk, and each tab SHALL keep its own mode. Other file types SHALL NOT enter Preview.

#### Scenario: Preview unsaved edits
- **WHEN** the user types in a markdown tab and presses ⌘⇧V
- **THEN** the rendered text includes the edits, the file on disk is unchanged and the status bar shows `PREVIEW`

#### Scenario: Mode kept per tab
- **WHEN** a markdown tab is in Preview and the user switches to another tab and back
- **THEN** it is still in Preview and the other tab keeps its own mode

#### Scenario: Non-markdown file
- **WHEN** the user presses ⌘⇧V on a `.sql` tab
- **THEN** nothing changes

#### Scenario: Links and images
- **WHEN** the user clicks an `http(s)` link or a relative `.md` link in the preview
- **THEN** the browser opens or the linked file opens in a tab; relative images load from the file's directory
