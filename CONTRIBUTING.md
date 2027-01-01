# Contributing

Vixi Memory is an open-source memory, shared across your AI providers and devices. Bug reports and small pull requests
are welcome. For anything larger, open an issue first: Vixi Memory stays small on purpose, and
[docs/DESIGN.md](docs/DESIGN.md) lists what is left out.

## Setup

You need Rust 1.90 or newer and Node 22 or newer.

```sh
npm --prefix web ci && npm --prefix web run build   # the window, built into the program
cargo test
cargo run -- status
```

`VIXI_MEMORY_HOME=/tmp/vm cargo run -- …` keeps a test memory away from your real one. `setup` also changes the settings
of your AI apps, so give it a `HOME` of its own too. With `VIXI_MEMORY_NO_BROWSER=1` the window's address is printed and
no browser opens.

## Rules

- **Simple beats clever.** Code reads top to bottom, names are plain words, and a comment says why, not what.
- **A fix comes with a test that failed before it.**
- **A claim comes with a number**, and the number with the command that made it.
- **Changes to merging, sharing, the local API or secrets** need a test for the bad case, and the matching change in
  `docs/`.
- What happens when the process is killed, the disk is full or two start at once is tried for real by
  `cargo test --test hard -- --ignored --nocapture`. Run it after a change to how things are stored or started.
- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass.

## Where things are

| | |
|---|---|
| `src/record.rs` | What is stored, and the rule that merges it |
| `src/store.rs` | The database |
| `src/sources/` | Readers for the past chats of each AI app. `cargo run --release --example sources` counts what they find |
| `src/project.rs` | Which project a folder belongs to |
| `src/topics.rs` | The place of a note on the map, and its strength |
| `src/recall.rs`, `src/model.rs`, `src/text.rs` | Finding and laying out what is relevant |
| `src/asker.rs` | Which chat asks, so that it does not find itself |
| `src/share/` | Keys, files, pairing and the four ways to share ([docs/SHARING.md](docs/SHARING.md)) |
| `src/server.rs`, `src/mcp.rs` | The local API ([docs/API.md](docs/API.md)) and the agents' tools |
| `src/float/` | The small window in the corner of an app |
| `web/` | What the windows show |
| `bench/` | Every number in the README and the paper |
