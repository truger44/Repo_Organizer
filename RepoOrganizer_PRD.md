# Product Requirements Document: RepoOrganizer

**Product Name:** RepoOrganizer (working title)  
**Document Version:** 1.0  
**Date:** December 24, 2026  
**Status:** Draft  
**Platforms:** Windows and Linux desktop  

---

## 1. Overview and Problem Statement

### Problem
Developers and creators who work across many GitHub repositories (especially in creative fields such as game development, 3D modeling, texturing, rigging, video generation, AI/ML experiments, and similar) struggle to keep their local checkouts organized by project type or task. Existing tools (GitHub Desktop, VS Code, raw terminal + folder structure) force users to either maintain a rigid manual folder hierarchy or constantly hunt for repositories. There is no lightweight desktop app focused on:

- Organizing repos by custom hierarchical categories/tasks
- Automatically cloning a repo into a designated workspace when it is added
- Instantly opening a terminal in that repository’s directory with one click/activation

### Solution
RepoOrganizer is a lightweight cross-platform desktop application that lets users catalog GitHub repositories, organize them into nested categories (e.g., Game Development → 3D Modeling / Texturing / Rigging, Video Generation, etc.), automatically clone them into a user-defined workspace on addition, and open a system terminal in the repository directory upon selection/activation.

### Goals
- Reduce time spent locating and switching between local repository checkouts
- Provide a single source of truth for personal repository organization independent of the filesystem folder structure
- Make “open terminal here” a one-click action from the organizer
- Deliver a small, fast, native-feeling application on both Windows and Linux

---

## 2. Target Users

- Solo developers and creators who maintain many personal or experimental GitHub repositories
- Artists/technical artists working in game development pipelines (3D modeling, texturing, rigging, animation)
- People doing video generation, AI research, or other task-oriented work that spans multiple repositories
- Users who prefer a dedicated organizer over relying solely on file explorer + terminal or a full IDE

Primary persona: A technical artist or indie developer who has 30–200 repositories across categories and wants fast terminal access without managing folders manually.

---

## 3. Goals and Success Metrics

### Primary Goals
1. Users can add a GitHub repository and have it automatically cloned into their workspace in under 30 seconds (network permitting).
2. Users can organize repositories into hierarchical categories and reorganize them easily.
3. Activating a repository opens a terminal in its directory with a single action.

### Success Metrics (post-launch)
- Time-to-first-clone: median < 45 seconds from adding URL to terminal ready
- Daily active users who open at least one terminal via the app
- Percentage of added repositories that remain organized in categories (vs. “Uncategorized”)
- User-reported reuse of downloaded repos. 

---

## 4. Functional Requirements

### 4.1 Workspace Management
- User can set and change a root workspace directory.
- All clones are placed under this workspace (recommended: flat or lightly nested by category; metadata is the source of truth for organization).
- App detects if a previously registered local path still exists.

### 4.2 Repository Addition
- User can add a repository by pasting a GitHub URL (https or git) or `owner/repo` shorthand.
- On add:
  - Validate the URL.
  - Prompt for (or auto-suggest) category assignment.
  - Clone the repository into the workspace using the system `git` binary.
  - Store metadata (name, remote URL, local path, category, date added, notes).
- Support optional shallow clone or branch selection (nice-to-have for MVP).
- Show progress and clear error messages for clone failures (auth, network, existing directory, etc.).

### 4.3 Organization by Category / Task
- Hierarchical categories (unlimited depth or practical limit of 3–4 levels).
- Examples:  
  - Video Generation  
  - Game Development  
    - 3D Modeling  
    - Texturing  
    - Rigging  
  - Research / Experiments
- Users can create, rename, recolor, reorder, and delete categories.
- Drag-and-drop or explicit move to reassign repositories between categories.
- Search and filter across all repositories and categories.
- Uncategorized bucket for newly added repos.
- Include a bookmark feature: repos bookmarked are shown in a horizonatal bar on the top of the app. 

### 4.4 Activation / Terminal Launch
- Selecting or activating a repository (double-click, dedicated button, or keyboard shortcut) opens a system terminal with the working directory set to the repository’s local path.
- Platform behavior:
  - **Windows:** Prefer Windows Terminal (`wt.exe -d <path>`). Fallbacks: PowerShell, Command Prompt.
  - **Linux:** Prefer `xdg-terminal-exec --dir=<path>` (XDG standard). Fallbacks to common terminals (gnome-terminal, konsole, kitty, alacritty, etc.).
- User-configurable preferred terminal command (advanced setting).
- Additional quick actions (should-have):
  - Open in file manager
  - Open in default editor / VS Code (`code .`)
  - Open remote URL in browser

### 4.5 Repository List and Status
- List view grouped by category accordion style.
- Display: name, local path (relative or absolute), remote URL, last opened, simple git status indicator (clean/dirty/ahead/behind if cheap to compute).
- Context menu and keyboard shortcuts for common actions.

### 4.6 Data Persistence
- Local SQLite (or equivalent) database for categories, repositories, and settings.
- No cloud sync required for MVP.
- Export/import of organization metadata (JSON) as a nice-to-have.

---

## 5. Non-Functional Requirements

- **Platforms:** Windows 10/11 and modern Linux distributions (Ubuntu, zorin, mint).
- **Performance:** App starts in < 1 second on typical hardware. Repository list with 200 entries feels instant. lazy loading when list is greater then 60.
- **Size:** Prefer a lightweight distribution (target installer < 20–30 MB if using a system-webview approach).
- **Dependencies:** Requires system `git` to be installed and available in PATH. Clear messaging if missing.
- **Security/Privacy:** All data stays local. No telemetry by default. Git credentials handled by the system git credential helper.
- **Accessibility:** Keyboard navigable, reasonable contrast, resizable UI.
- **Reliability:** Graceful handling of missing directories, failed clones, and terminal launch failures.

---

## 6. User Flows

### Add and Organize a Repository
1. User opens app and selects “Add Repository”.
2. Pastes GitHub URL.
3. Chooses or creates a category (e.g., Game Development → Texturing).
4. App clones into workspace and adds entry.
5. Repository appears under the chosen category.

### Activate Repository
1. User browses or searches for a repository in a text field.
2. user clicks on repo card that has (title, category, date last modified)
  1. upon user clicking on the card in the left column; The right column displays that repos readme.md file. so the user can browse it.
2. Double-clicks or clicking “Open Terminal” button.
3. System terminal opens with working directory set to the repo.
4. App records last-opened timestamp.

### Reorganize
1. User drags a repository from one category to another (or uses move dialog).
2. Metadata updates immediately; local path does not need to move (optional future feature to move on disk).
3. user can asign a category icon to allow visual distinction at a glance of what each repo does.

## Mangement
1. User is able to select the trash can icon which places checkboxes to the left of each repo in the list. 
2. user can select multiple repos to delete at a time.
3. user gets option to remove repo from this library or from computer
  4. user gets confirmation page before any files are deleted.
  5. files are deleted to the repsective system wastebin and not removed with "rm" s othey can be recovered.

---

## 7. Technical Considerations (High-Level)

Recommended stack for cross-platform Windows + Linux with good system integration and small footprint:

- **Tauri 2** (Rust backend + web frontend such as React/Svelte/Vue + TypeScript)
  - Excellent for spawning processes (git clone, terminal launch)
  - Official shell, dialog, and filesystem plugins
  - Small binaries and low memory usage
- Alternative: Electron if pure JavaScript team and binary size is not a concern.

Key implementation notes:
- Use system `git` via shell for cloning and status checks.
- Terminal launch logic must include robust fallbacks and user override.
- Store absolute paths; resolve relative to workspace root when possible.
- SQLite for structured data (categories as adjacency list or nested set).

---

## 8. Prioritization (MVP)

**Must Have**
- Set workspace root
- Add repository via URL + auto-clone
- Hierarchical categories
- Assign / move repositories
- Open terminal in repo directory (Windows + Linux)
- Basic search

**Should Have**
- Open in file manager / editor
- Simple git status badge
- Keyboard shortcuts
- Preferred terminal setting

**Could Have / Later**
- Embedded terminal
- Git pull/push buttons
- Bulk operations
- Theme customization
- Multi-remote / non-GitHub support
- Cloud sync of organization metadata

**Out of Scope for MVP**
- Full Git GUI (commit, branch, merge UI)
- Issue/PR browsing
- Team collaboration features
- macOS (can be added later with same codebase)

---

## 9. Assumptions and Risks

### Assumptions
- Users have `git` installed and configured.
- Users primarily work with GitHub (public or private with existing credential helper).
- Most users will keep the local checkout path stable after cloning.

### Risks
- Terminal emulator detection on Linux is fragmented → mitigated by `xdg-terminal-exec` + fallbacks + user override.
- Large monorepos or slow networks make cloning feel sluggish → show progress and allow background operation, cancel button.
- Users expect the folder structure on disk to mirror categories → document that organization is metadata-driven by default; optional future “move on disk” feature.

---

## 10. Open Questions

- Should the app enforce or encourage a folder structure that matches categories on disk?
  - yes
- Preferred default clone depth / options?
  - main, master only
- Any specific terminal emulators that must be first-class on Linux?
  - no
- Desired visual style 
  - minimal

---

## 11. Appendix: Example Category Structure

```
Video Generation
Game Development
  ├── 3D Modeling
  ├── Texturing
  ├── Rigging
  └── Animation
Research
  ├── LLM Experiments
  └── Computer Vision
Tools & Scripts
Uncategorized
```

---

*End of PRD*
