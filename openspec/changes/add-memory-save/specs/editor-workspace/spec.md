## ADDED Requirements

### Requirement: Save to memory
The app SHALL store the current buffer in memory for its file path when the user saves with ⌘S or the menu. It SHALL never write the file to disk. Saved buffers SHALL last until the folder, window or app closes.

#### Scenario: Save and switch
- **WHEN** the user edits file A, saves, opens file B and reopens A
- **THEN** no discard prompt appears and A shows the saved text while its disk contents remain unchanged

#### Scenario: Save clears the modified state
- **WHEN** the user saves a modified buffer
- **THEN** the modification indicator clears, the status bar reports the file as saved in memory and undo history is kept

#### Scenario: Unsaved edits after a save
- **WHEN** the user edits a memory-saved file again and switches files
- **THEN** the discard prompt appears and confirming keeps the earlier memory save

#### Scenario: Leaving the workspace
- **WHEN** memory saves exist and the user opens another folder, closes the window or quits
- **THEN** a prompt warns that memory saves will be lost and Cancel keeps the workspace intact
