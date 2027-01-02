# rustname

## Deutsch

rustname ist eine plattformübergreifende Desktop-Anwendung für Windows, Linux und macOS. Sie zeigt Datei-Umbenennungsvorschläge zur Prüfung an und führt erst nach Bestätigung sichere Umbenennungen aus.

## English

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
It also supports tray actions, drag-and-drop file import, and persistent settings for autostart, Explorer integration, naming schemas, media defaults, language, optional AI, and metadata lookup.

## Configuration

Copy `config/rules.toml` to `%APPDATA%\rustname\rules.toml` on Windows, `~/.config/rustname/rules.toml` on Linux, or the equivalent macOS application-support directory.

Set `series_schema` and `movie_schema` to customize output. `learned.json` is stored automatically in the rustname config directory after GUI corrections.

## Optional AI feature

```powershell
cargo build --workspace --features ai
```

The `Suggester` and `MetadataProvider` traits are available behind the `ai` feature flag. No provider is enabled by default.

## Explorer and installer integration

- Windows: run `scripts\install-windows.ps1 -EnableAutostart -EnableExplorer`
- Linux: run `scripts/install-linux.sh --autostart`
- macOS: place the app as `rustname.app` and run `scripts/install-macos.sh --autostart`

### Windows context-menu testing

The Windows entry runs `rustname.exe --rename "<path>"`. When Explorer starts a process per selected file, rustname collects requests for 400 ms and opens a single preview containing the combined selection. A direct `--rename "<path1>" "<path2>" ...` invocation opens the preview when no instance is running, or forwards the paths to the running instance.
The Windows app is linked as a GUI-subsystem executable, so launching it from Explorer or Autostart does not open a console window. Rename-triggered windows stay hidden during the 400 ms collection interval and appear once with the complete selection.

The per-user registry integration adds file and folder verbs under `HKCU\Software\Classes` and can be toggled in Settings without administrator rights. On Windows 11 the classic registry verb may appear under **Show more options** (or with Shift+right-click).
Folder names are parsed without treating their last dotted segment as a file
extension; for example, `From S04E10.x265-FuN` becomes `From S04E10`.
Windows autostart uses the current user's `Run` key and starts rustname with
`--background`, which creates the tray process without showing the main window.

Build the Windows installer with Inno Setup 6 after building the release binary:

```powershell
cargo build --release -p rustname-app
iscc /DMyAppVersion=0.1.4 installer\rustname.iss
```

The installer targets `%LOCALAPPDATA%\Programs\rustname`, needs no elevation,
checks both Explorer integration and autostart by default, creates a Start Menu
shortcut, and offers an optional launch checkbox. It asks whether to remove
user settings, learned aliases, and undo data during uninstall. The installer
requests a graceful shutdown of a running rustname instance before update or
removal. Unsigned builds may trigger a Windows SmartScreen warning; release
signing can be enabled by adding a trusted certificate and signing step to
GitHub Actions.

#### Windows acceptance test

1. Run `rustname-setup-<version>.exe` and leave both integration options checked.
2. Select eight files in Explorer, then use **Show more options → Mit rustname umbenennen** (or Shift+right-click).
3. Confirm one preview window contains eight rows; apply the rename and use **Rückgängig** from the tray or window.
4. Reboot and confirm rustname starts in the tray without opening the preview.
5. Uninstall rustname and confirm the Explorer verbs and Run-key value are gone. Choose whether to remove user data in the uninstall prompt.

The optional direct Windows 11 menu integration is not yet implemented; its
packaging and signing requirements are described in [docs/WIN11_MENU.md](docs/WIN11_MENU.md).

## Deinstallation

- Windows: `scripts\uninstall-windows.ps1`
- Linux: `scripts/uninstall-linux.sh`
- macOS: `scripts/uninstall-macos.sh`

## Development

```powershell
cargo test --workspace
cargo fmt --all
cargo clippy --workspace --all-targets --all-features
```

## Project structure

- `rustname-core`: parsing, naming rules, learning data, collision handling, and undo
- `rustname-app`: egui GUI, tray menu, drag-and-drop, IPC, and OS integration
- `tests/fixtures/cases.toml`: 100 data-driven rename cases

The core test suite includes idempotency and safe-name checks. Run the complete validation with:

```powershell
cargo test --workspace --all-features
cargo clippy --workspace --all-targets --all-features -- -D warnings
```
