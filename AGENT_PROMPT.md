# Implement the macOS GPUI editor proof of concept

Work in this repository. Implement the existing OpenSpec change `add-gpui-editor-poc` end to end. Read local instructions and the proposal, design, both specs and tasks under `openspec/changes/add-gpui-editor-poc/`. Preserve unrelated work. Use the existing change directly. If available, run `openspec validate add-gpui-editor-poc --strict` before and after implementation.

Start with a compiling Rust window and an editable GPUI Kit Editor. Check the actual APIs and examples at the chosen revision of https://github.com/longbridge/gpui-kit. Use the compatible GPUI dependency from that revision, avoid duplicate GPUI types, pin revisions or exact releases, and commit Cargo.lock with the code if committing. Keep one crate. If blocked by incompatible APIs, investigate compatible revisions before proposing another stack.

Then wire the sidebar to the real filesystem. The demo must work with `cargo run --release -- "/path/to/my repo"` and via a macOS folder picker. I want to browse my own dbt project, click a nested SQL file, type, undo, resize the sidebar and switch files without touching the originals. Never hardcode the demo tree. Keep the editor plain text and omit every deferred feature.

Implement in tasks.md order. Mark completed items as you go. Run tests and the release build, exercise the app on macOS and record measured results as described in design.md. If the host cannot run macOS UI checks, finish portable work, leave unverified tasks open and give exact reproduction steps. Never invent results.

Return the run command, dependency versions, checks and measurements, limitations and any remaining tasks. Stop at this POC. Leave the change open for my review.
