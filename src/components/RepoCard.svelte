<script lang="ts">
  import { categoryPath } from "$lib/filterRepos";
  import { app, REPO_DRAG_MIME, setRepoBookmarked } from "$lib/stores.svelte";
  import type { Repository } from "$lib/types";

  let {
    repo,
    onclick,
    ondblclick,
    onrequestmove,
  }: {
    repo: Repository;
    onclick: () => void;
    ondblclick: () => void;
    onrequestmove: () => void;
  } = $props();

  const path = $derived(categoryPath(app.categories, repo.category_id));
  const when = $derived(formatDate(repo.last_modified ?? repo.date_added));
  let pending = $state(false);
  let lastToggleAt = 0;

  function formatDate(iso: string): string {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return iso;
    return d.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
  }

  function swallowStar(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
  }

  function toggleBookmark(e: MouseEvent) {
    swallowStar(e);
    if (pending) return;
    const now = Date.now();
    if (now - lastToggleAt < 400) return;
    lastToggleAt = now;
    pending = true;
    void setRepoBookmarked(repo.id, !repo.is_bookmarked).finally(() => {
      pending = false;
    });
  }

  function onDragStart(e: DragEvent) {
    const dt = e.dataTransfer;
    if (!dt) return;
    dt.effectAllowed = "move";
    dt.setData(REPO_DRAG_MIME, repo.id);
    dt.setData("text/plain", repo.id);
  }

  function openMoveMenu(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    onrequestmove();
  }
</script>

<div
  class={["card", { selected: app.selectedRepoId === repo.id, missing: !repo.path_exists }]}
  role="group"
  draggable="true"
  ondragstart={onDragStart}
  oncontextmenu={openMoveMenu}
>
  <button
    type="button"
    class={["star", { pending }]}
    aria-busy={pending}
    aria-disabled={pending}
    aria-label={repo.is_bookmarked ? "Remove bookmark" : "Bookmark repository"}
    aria-pressed={repo.is_bookmarked}
    onclick={toggleBookmark}
    ondblclick={swallowStar}
  >
    {repo.is_bookmarked ? "★" : "☆"}
  </button>
  <button type="button" class="body" {onclick} {ondblclick} draggable="true" ondragstart={onDragStart}>
    <span class="name">{repo.name}</span>
    <span class="meta">{path}</span>
    <span class="meta">{when}</span>
  </button>
</div>

<style>
  .card {
    display: flex;
    flex-direction: row;
    align-items: stretch;
    width: 100%;
    border-bottom: 1px solid var(--border);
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

  .star {
    flex: 0 0 auto;
    align-self: center;
    border: none;
    border-radius: 0;
    background: transparent;
    padding: 0.2rem 0.15rem 0.2rem 0.45rem;
    color: var(--muted);
    font-size: 1rem;
    line-height: 1;
  }

  .star.pending {
    opacity: 0.55;
    cursor: default;
  }

  .star:hover {
    background: transparent;
    color: var(--text);
  }

  .star[aria-pressed="true"] {
    color: var(--accent);
  }

  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.1rem;
    min-width: 0;
    text-align: left;
    border: none;
    border-radius: 0;
    background: transparent;
    padding: 0.45rem 0.7rem 0.45rem 0.35rem;
    min-height: 4.25rem;
  }

  .body:hover {
    background: transparent;
  }

  .name {
    font-weight: 600;
  }

  .meta {
    color: var(--muted);
    font-size: 0.8rem;
  }
</style>
