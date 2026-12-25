# RepoOrganizer

Repo organizer is a basic rust tauri windows application that helps users to bookmark and easily download git repos.
clicking the terminal button or double clicking the repo card automaticly opens the default terminal in that repos folder path.

Library metadata lives in a local SQLite database. Git uses your existing credential helper.

## Features

- Clone from a GitHub URL, `github.com/owner/repo`, or `owner/repo` (F4 or **+ Add**)
- Nested categories with colors and icons; clones sit in matching folders under your workspace
- README preview, bookmarks, search (Ctrl+K)
- Open terminal (Enter), File Explorer, browser remote, or a detected editor
- Git status badges (clean / dirty / ahead / behind)
- Remove from the library, or send clone folders to the Recycle Bin

## Requirements

- Windows 10 or 11
- [Git for Windows](https://git-scm.com/download/win) on `PATH` (`git --version`)
- [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) (the NSIS installer can download the Evergreen bootstrapper)
- [pnpm](https://pnpm.io/) 10, Node.js, and a Rust toolchain for building from source if not using the compiled exe.

## Run from source

```bash
pnpm install
pnpm tauri dev
```

## Tests

```bash
pnpm test
cd src-tauri && cargo test
```

## Release installer

```bash
pnpm tauri build
```

NSIS output can be found at: `src-tauri/target/release/bundle/nsis/`.

## Usage

1. Open Settings and choose a workspace folder. **+ Add** stays disabled until you do.
2. Press F4 (or Ctrl+N) and paste a GitHub address. The app strips `https://github.com/` and `github.com/` for you.
3. Clones land under the workspace, mirroring the category tree:

```
<workspace>/
  Uncategorized/
    Hello-World/
  Game-Development/
    Texturing/
      Some-Repo/
```

4. Select a card to preview the README. Double-click or Enter opens a terminal in that folder.
5. Right-click a card for File Explorer, GitHub, or **Open with** (VS Code, Cursor, JetBrains, Visual Studio, Sublime, Zed, plus any `.exe` you add in Settings).
6. Missing folders show **Missing on disk**. You can remove the library row. Delete-from-disk sends to the Recycle Bin.

If Git is missing, a banner asks you to install Git for Windows and restart.

### Keyboard

| Key | Action |
| --- | --- |
| F4 or Ctrl+N | Add repository |
| Ctrl+K | Focus search |
| Enter | Open terminal for the selected repo |
| Delete | Select-mode for remove |
| Escape | Close dialogs, menus, or selection |

## Data on disk

SQLite file: `%APPDATA%\com.repoorganizer.app\repoorganizer.db` (Tauri app data dir). Workspace clones are ordinary Git checkouts you already chose.

## License

MIT. See [LICENSE](LICENSE).
