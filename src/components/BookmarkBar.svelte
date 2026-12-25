<script lang="ts">
  import { app, selectRepository } from "$lib/stores.svelte";

  const bookmarked = $derived(app.repositories.filter((r) => r.is_bookmarked));
</script>

{#if bookmarked.length > 0}
  <nav class="bar" aria-label="Bookmarked repositories">
    {#each bookmarked as repo (repo.id)}
      <button
        type="button"
        class={["chip", { selected: app.selectedRepoId === repo.id }]}
        onclick={() => void selectRepository(repo.id)}
      >
        {repo.name}
      </button>
    {/each}
  </nav>
{/if}

<style>
  .bar {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    gap: 0.35rem;
    overflow-x: auto;
    padding: 0.4rem 0.9rem;
    border-bottom: 1px solid var(--border);
    min-height: 0;
  }

  .chip {
    flex: 0 0 auto;
    padding: 0.2em 0.7em;
    font-size: 0.85rem;
    border-radius: 999px;
    white-space: nowrap;
  }

  .chip.selected {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
</style>
