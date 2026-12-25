<script lang="ts">
  import { onMount } from "svelte";
  import AddRepoDialog from "../components/AddRepoDialog.svelte";
  import CategoryTree from "../components/CategoryTree.svelte";
  import SettingsPane from "../components/SettingsPane.svelte";
  import { app, loadApp } from "$lib/stores.svelte";

  let settingsOpen = $state(false);
  let addOpen = $state(false);

  onMount(() => {
    void loadApp();
  });
</script>

<div class="app">
  <header>
    <span class="title">RepoOrganizer</span>
    <div class="header-actions">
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

  {#if app.git && !app.git.present}
    <div class="banner" role="alert">
      Git not found. Install Git for Windows and restart.
    </div>
  {/if}

  <div class="body">
    <CategoryTree />
    <main>
      <p class="muted">
        {#if app.settings?.workspace_root}
          Workspace: {app.settings.workspace_root}
        {:else}
          Choose a workspace folder in settings to get started.
        {/if}
      </p>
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

<style>
  .app {
    min-height: 100vh;
    display: grid;
    grid-template-rows: auto auto 1fr auto;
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
    grid-template-columns: minmax(200px, 240px) 1fr;
    min-height: 0;
  }

  main {
    padding: 1.2rem 0.9rem;
    min-width: 0;
  }

  .muted {
    color: var(--muted);
  }

  footer {
    padding: 0.45rem 0.9rem;
    border-top: 1px solid var(--border);
    color: var(--muted);
    font-size: 0.85rem;
  }
</style>
