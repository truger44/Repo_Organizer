<script lang="ts">
  import { onMount } from "svelte";
  import AddRepoDialog from "../components/AddRepoDialog.svelte";
  import BookmarkBar from "../components/BookmarkBar.svelte";
  import CategoryTree from "../components/CategoryTree.svelte";
  import ConfirmDeleteDialog from "../components/ConfirmDeleteDialog.svelte";
  import MoveRepoDialog from "../components/MoveRepoDialog.svelte";
  import ReadmePane from "../components/ReadmePane.svelte";
  import RepoList from "../components/RepoList.svelte";
  import SearchField from "../components/SearchField.svelte";
  import SettingsPane from "../components/SettingsPane.svelte";
  import {
    app,
    chooseWorkspaceFolder,
    closeRepoContextMenu,
    enterSelectMode,
    exitSelectMode,
    loadApp,
    openRepoTerminal,
  } from "$lib/stores.svelte";

  const hasWorkspace = $derived(Boolean(app.settings?.workspace_root));

  let settingsOpen = $state(false);
  let addOpen = $state(false);
  let addCloning = $state(false);
  let moveRepoId = $state<string | null>(null);
  let deleteOpen = $state(false);

  onMount(() => {
    void loadApp();
  });

  function isTypingTarget(el: EventTarget | null): boolean {
    if (!(el instanceof HTMLElement)) return false;
    const tag = el.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
    return el.isContentEditable;
  }

  function dialogOpen(): boolean {
    return addOpen || deleteOpen || moveRepoId !== null;
  }

  function onGlobalKey(e: KeyboardEvent) {
    if (e.isComposing) return;
    const typing = isTypingTarget(e.target);
    const mod = e.ctrlKey || e.metaKey;

    if (e.key === "Escape") {
      if (app.contextMenu) {
        closeRepoContextMenu();
      } else if (addOpen) {
        if (!addCloning) addOpen = false;
      } else if (moveRepoId) {
        moveRepoId = null;
      } else if (deleteOpen) {
        deleteOpen = false;
      } else if (settingsOpen) {
        settingsOpen = false;
      } else if (app.selectMode) {
        exitSelectMode();
      } else if (app.selectedRepoId) {
        app.selectedRepoId = null;
        app.readme = null;
      }
      return;
    }

    if (mod && e.key.toLowerCase() === "k") {
      e.preventDefault();
      document.getElementById("repo-search")?.focus();
      return;
    }

    if ((mod && e.key.toLowerCase() === "n") || e.key === "F4") {
      e.preventDefault();
      if (dialogOpen()) return;
      if (!hasWorkspace) {
        settingsOpen = true;
        return;
      }
      addOpen = true;
      return;
    }

    if (e.key === "Delete" && !typing && !dialogOpen()) {
      e.preventDefault();
      enterSelectMode();
      return;
    }

    if (e.key === "Enter" && !dialogOpen() && !settingsOpen) {
      const fromSearch =
        e.target instanceof HTMLElement && e.target.id === "repo-search";
      if (typing && !fromSearch) return;
      const id = app.selectedRepoId;
      if (!id) return;
      const repo = app.repositories.find((r) => r.id === id);
      if (!repo?.path_exists) return;
      e.preventDefault();
      void openRepoTerminal(id);
    }
  }
</script>

<svelte:window
  onkeydown={onGlobalKey}
  onclick={closeRepoContextMenu}
/>

<div class="app">
  <header>
    <span class="title">RepoOrganizer</span>
    <div class="header-actions">
      {#if app.selectMode}
        <button
          type="button"
          onclick={() => {
            exitSelectMode();
            deleteOpen = false;
          }}
        >
          Cancel
        </button>
        <button
          type="button"
          class="gear"
          disabled={app.selectedIds.length === 0}
          onclick={() => (deleteOpen = true)}
        >
          Remove
        </button>
      {:else}
        <button
          type="button"
          class="gear"
          aria-label="Remove repositories"
          onclick={enterSelectMode}
        >
          🗑
        </button>
      {/if}
      <button
        type="button"
        class="add-repo"
        aria-label="Add repository"
        aria-keyshortcuts="F4"
        title={hasWorkspace ? "Add repository (F4)" : "Choose a workspace folder first"}
        disabled={!hasWorkspace}
        onclick={() => {
          if (!hasWorkspace) return;
          addOpen = true;
        }}
      >
        + Add
      </button>
      <button
        type="button"
        class="gear"
        aria-label="Settings"
        onclick={() => (settingsOpen = !settingsOpen)}
      >
        ⚙
      </button>
    </div>
  </header>

  <BookmarkBar />

  {#if app.git && !app.git.present}
    <div class="banner" role="alert">
      Git not found. Install Git for Windows and restart.
    </div>
  {/if}

  {#if app.settings && !app.settings.workspace_root}
    <div class="banner workspace" role="status">
      Choose a workspace folder before adding repositories.
      <button type="button" onclick={() => void chooseWorkspaceFolder()}>Choose folder</button>
    </div>
  {/if}

  <div class="body">
    <CategoryTree />
    <section class="repos" aria-label="Repository list">
      <div class="search-wrap">
        <SearchField bind:value={app.searchQuery} />
      </div>
      <RepoList onrequestmove={(id) => (moveRepoId = id)} />
    </section>
    <main>
      <ReadmePane />
    </main>
  </div>

  <footer>
    {#if app.git?.present}
      Git: {app.git.version}
    {:else if app.git}
      Git: not found
    {:else}
      Git: …
    {/if}
  </footer>
</div>

<SettingsPane bind:open={settingsOpen} />
<AddRepoDialog bind:open={addOpen} bind:cloning={addCloning} />
<MoveRepoDialog bind:repoId={moveRepoId} />
<ConfirmDeleteDialog bind:open={deleteOpen} />

<style>
  .app {
    height: 100vh;
    min-height: 100vh;
    display: flex;
    flex-direction: column;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.6rem 0.9rem;
    border-bottom: 1px solid var(--border);
  }

  .title {
    font-weight: 600;
  }

  .header-actions {
    display: flex;
    gap: 0.35rem;
  }

  .gear {
    font-size: 1.15rem;
    padding: 0.2em 0.5em;
    line-height: 1;
  }

  .add-repo {
    font-size: 0.95rem;
    font-weight: 700;
    letter-spacing: 0.01em;
    padding: 0.4em 0.9em;
    line-height: 1.2;
    color: #0b1220;
    background: var(--accent);
    border-color: #8bb8ff;
    box-shadow: 0 0 0 1px rgba(110, 168, 254, 0.35);
  }

  .add-repo:hover:not(:disabled) {
    background: #8bb8ff;
    filter: none;
  }

  .banner {
    background: #3b1515;
    color: var(--danger);
    padding: 0.5rem 0.9rem;
  }

  .banner.workspace {
    background: #1b2433;
    color: var(--text);
    display: flex;
    align-items: center;
    gap: 0.75rem;
    flex-wrap: wrap;
  }

  .body {
    display: grid;
    grid-template-columns: minmax(180px, 220px) minmax(220px, 320px) minmax(0, 1fr);
    flex: 1;
    min-height: 0;
  }

  .repos {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-right: 1px solid var(--border);
  }

  .search-wrap {
    padding: 0.5rem 0.55rem;
    border-bottom: 1px solid var(--border);
  }

  main {
    min-width: 0;
    min-height: 0;
  }

  footer {
    padding: 0.45rem 0.9rem;
    border-top: 1px solid var(--border);
    color: var(--muted);
    font-size: 0.85rem;
  }
</style>
