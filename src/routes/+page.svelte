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
  import { app, enterSelectMode, exitSelectMode, loadApp } from "$lib/stores.svelte";

  let settingsOpen = $state(false);
  let addOpen = $state(false);
  let moveRepoId = $state<string | null>(null);
  let deleteOpen = $state(false);

  onMount(() => {
    void loadApp();
  });
</script>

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
      <button type="button" class="gear" aria-label="Add repository" onclick={() => (addOpen = true)}>
        +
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
<AddRepoDialog bind:open={addOpen} />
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

  .banner {
    background: #3b1515;
    color: var(--danger);
    padding: 0.5rem 0.9rem;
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
