<script lang="ts">
  import { categoryPath } from "$lib/filterRepos";
  import { app } from "$lib/stores.svelte";
  import type { Repository } from "$lib/types";

  let {
    repo,
    onclick,
    ondblclick,
  }: { repo: Repository; onclick: () => void; ondblclick: () => void } = $props();

  const path = $derived(categoryPath(app.categories, repo.category_id));
  const when = $derived(formatDate(repo.last_modified ?? repo.date_added));

  function formatDate(iso: string): string {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    return d.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
  }
</script>

<button
  type="button"
  class={["card", { selected: app.selectedRepoId === repo.id, missing: !repo.path_exists }]}
  {onclick}
  {ondblclick}
>
  <span class="name">{repo.name}</span>
  <span class="meta">{path}</span>
  <span class="meta">{when}</span>
</button>

<style>
  .card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.1rem;
    width: 100%;
    text-align: left;
    border: none;
    border-radius: 0;
    border-bottom: 1px solid var(--border);
    background: transparent;
    padding: 0.45rem 0.7rem;
    min-height: 4.25rem;
  }

  .card:hover {
    background: var(--bg-hover);
  }

  .card.selected {
    background: var(--bg-hover);
    box-shadow: inset 2px 0 0 var(--accent);
  }

  .card.missing .name {
    color: var(--danger);
  }

  .name {
    font-weight: 600;
  }

  .meta {
    color: var(--muted);
    font-size: 0.8rem;
  }
</style>
