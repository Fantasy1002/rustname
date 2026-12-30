# rustname

rustname is a cross-platform desktop application for previewing and applying intelligent file renames on Windows, Linux, and macOS.

## Current status

Milestone 1 provides `rustname-core`, the dependency-light naming engine used by the desktop app.

It recognizes:
- TV series names in `SxxEyy`, `sxe`, `NxE`, and Staffel/Folge formats
- double episodes
- anime fansub names
- movies with years
- common junk tokens, hosts, hashes, and release suffixes
- subtitle language suffixes
- screen recording and photo-style names

The engine also exposes local rules, learned aliases/trash tokens, configurable series/movie schemas, fuzzy title matching, and OS-safe name cleanup.

The desktop app includes a rename preview, editable names, hint refresh, apply/undo actions, and a minimal tray-capable shell.

## Development

```powershell
cargo test --workspace
cargo fmt --all
cargo clippy --workspace --all-targets --all-features
```
