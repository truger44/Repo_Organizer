# RepoOrganizer

Windows-first desktop app for cloning GitHub repositories into a local workspace, grouping them in a category tree, and opening them in a terminal, File Explorer, or VS Code.

## Requirements

- **Windows 10/11** (this MVP ships an NSIS installer only)
- **Git for Windows** on `PATH` (`git --version` must work). Cloning, status badges, and most actions need Git.
- **WebView2** — the installer downloads the Evergreen bootstrapper if the runtime is missing (`downloadBootstrapper`)
- **VS Code** (`code` on `PATH`) only if you use “Open in VS Code”

## Workspace layout

Pick a workspace folder in Settings before adding repositories. Clones land under that root, mirroring the category tree:

```
<workspace>/
  Uncategorized/
    Hello-World/
  Game-Development/
    Texturing/
      Some-Repo/
```

Moving a repo to another category moves its folder on disk the same way.

## Using the app

1. Install, launch, choose a workspace folder (Add is disabled until you do).
2. Add a GitHub URL or `owner/repo`. Clone failures (auth, network, destination exists) show git stderr in the dialog.
3. Select a card to preview README. Double-click or Enter opens a terminal in that folder.
4. Missing folders show **Missing on disk**; Open Terminal is disabled; you can **Remove from library**.
5. Delete can remove library rows only, or send clone folders to the **Recycle Bin** (never a permanent delete from the app).

Git not found: a banner asks you to install Git for Windows and restart.

## Develop

```
pnpm install
pnpm tauri dev
```

Release installer (NSIS):

```
pnpm tauri build
```

The setup executable is written under `src-tauri/target/release/bundle/nsis/`.
