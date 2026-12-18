## 1. Bootstrap

- [x] 1.1 Resolve and pin compatible GPUI and GPUI Kit dependencies. Generate Cargo.lock.
- [ ] 1.2 Launch one macOS window with a plain editable buffer and working clipboard shortcuts.

## 2. Workspace and navigation

- [ ] 2.1 Build the light/dark split layout, resizable divider, path header, status bar and empty state.
- [ ] 2.2 Support a folder argument and native picker, including cancellation and invalid paths.
- [ ] 2.3 Implement lazy directory reads, ordering, expansion and recoverable errors.

## 3. File editing

- [ ] 3.1 Open real UTF-8 files asynchronously with stale-result protection.
- [ ] 3.2 Implement dirty state, discard protection, undo and redo. Verify no disk writes.

## 4. Verification

- [x] 4.1 Test sorting, lazy loading, decoding, stale requests and discard decisions using temporary fixtures.
- [x] 4.2 Run formatting, checks, tests and release build. Document setup and usage.
- [ ] 4.3 Exercise every spec scenario on macOS and compare file hashes before and after editing.
- [ ] 4.4 Record release measurements, limitations and a recommendation on continuing with GPUI.
