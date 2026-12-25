<script lang="ts">
  import { categoryPath } from "$lib/filterRepos";
  import {
    app,
    closeRepoContextMenu,
    loadEditors,
    loadGitStatus,
    openRepoContextMenu,
    openRepoEditor,
    openRepoFileManager,
    openRepoRemote,
    checkRepoUpdate,
    openRepoTerminal,
    removeReposFromLibrary,
    REPO_DRAG_MIME,
    setRepoBookmarked,
    toggleRepoSelected,
  } from "$lib/stores.svelte";
  import type { GitStatus, Repository } from "$lib/types";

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

  const checked = $derived(app.selectedIds.includes(repo.id));

  const path = $derived(categoryPath(app.categories, repo.category_id));
  const when = $derived(formatDate(repo.last_modified ?? repo.date_added));
  const badge = $derived<GitStatus | "missing" | null>(
    repo.path_exists
      ? Object.hasOwn(app.gitStatuses, repo.id)
        ? app.gitStatuses[repo.id]
        : null
      : "missing",
  );
  let pending = $state(false);
  let lastToggleAt = 0;
  const menu = $derived(app.contextMenu?.repoId === repo.id ? app.contextMenu : null);
  let openWithOpen = $state(false);
  const flyoutLeft = $derived(menu ? menu.x + 200 > (globalThis.innerWidth ?? 1200) : false);

  $effect(() => {
    if (menu) {
      openWithOpen = false;
      void loadEditors().catch(() => {
        /* menu still offers Settings via empty state */
      });
    }
  });

  $effect(() => {
    if (repo.path_exists) void loadGitStatus(repo.id);
  });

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
    if (app.selectMode) {
      e.preventDefault();
      return;
    }
    const dt = e.dataTransfer;
    if (!dt) return;
    dt.effectAllowed = "move";
    dt.setData(REPO_DRAG_MIME, repo.id);
    dt.setData("text/plain", repo.id);
  }

  function openCardMenu(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (app.selectMode) return;
    openRepoContextMenu(repo.id, e.clientX, e.clientY);
  }

  function runMenu(fn: () => void) {
    closeRepoContextMenu();
    fn();
  }

  function onCheck(e: Event) {
    e.stopPropagation();
    toggleRepoSelected(repo.id);
  }

  function onCardClick() {
    if (app.selectMode) {
      toggleRepoSelected(repo.id);
      return;
    }
    onclick();
  }

  function onCardDblClick() {
    if (app.selectMode) return;
    ondblclick();
  }
</script>

<div
  class={[
    "card",
    {
      selected: !app.selectMode && app.selectedRepoId === repo.id,
      checked: app.selectMode && checked,
      missing: !repo.path_exists,
    },
  ]}
  role="group"
  draggable={!app.selectMode}
  ondragstart={onDragStart}
  oncontextmenu={openCardMenu}
>
  {#if app.selectMode}
    <label class="pick">
      <input type="checkbox" checked={checked} onchange={onCheck} onclick={(e) => e.stopPropagation()} />
    </label>
  {/if}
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
  <button
    type="button"
    class="body"
    onclick={onCardClick}
    ondblclick={onCardDblClick}
    draggable={!app.selectMode}
    ondragstart={onDragStart}
  >
    <span class="name-row">
      <span class="name">{repo.name}</span>
      {#if badge}
        <span class={["badge", badge]}>{badge === "missing" ? "Missing on disk" : badge}</span>
      {/if}
    </span>
    <span class="meta">{path}</span>
    <span class="meta">{when}</span>
  </button>
  {#if !repo.path_exists}
    <button
      type="button"
      class="remove-missing"
      onclick={(e) => {
        e.stopPropagation();
        void removeReposFromLibrary([repo.id]);
      }}
    >
      Remove from library
    </button>
  {/if}
</div>

{#if menu}
  <div
    class="menu"
    style:left="{menu.x}px"
    style:top="{menu.y}px"
    role="menu"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => e.stopPropagation()}
  >
    <button
      type="button"
      role="menuitem"
      disabled={!repo.path_exists}
      onclick={() => runMenu(() => void openRepoTerminal(repo.id))}
    >
      Open terminal
    </button>
    <button
      type="button"
      role="menuitem"
      disabled={!repo.path_exists || app.updateBusyId === repo.id}
      onclick={() => runMenu(() => void checkRepoUpdate(repo.id))}
    >
      Check for update
    </button>
    <button
      type="button"
      role="menuitem"
      disabled={!repo.path_exists}
      onclick={() => runMenu(() => void openRepoFileManager(repo.id))}
    >
      Open in File Explorer
    </button>
    <div class="open-with">
      <button
        type="button"
        role="menuitem"
        aria-haspopup="menu"
        aria-expanded={openWithOpen}
        disabled={!repo.path_exists}
        onclick={(e) => {
          e.stopPropagation();
          openWithOpen = !openWithOpen;
        }}
      >
        Open with
      </button>
      {#if openWithOpen}
        <div class={["flyout", { left: flyoutLeft }]} role="menu">
          {#if app.editorsLoading && app.editors.length === 0}
            <span class="empty">Looking for editors…</span>
          {:else if app.editors.length === 0}
            <span class="empty">No editors found. Add one in Settings.</span>
          {:else}
            {#each app.editors as editor (editor.id)}
              <button
                type="button"
                role="menuitem"
                disabled={!repo.path_exists}
                onclick={() => runMenu(() => void openRepoEditor(repo.id, editor.id))}
              >
                {editor.name}
              </button>
            {/each}
          {/if}
        </div>
      {/if}
    </div>
    <button type="button" role="menuitem" onclick={() => runMenu(() => void openRepoRemote(repo.id))}>
      Open remote
    </button>
    <button type="button" role="menuitem" onclick={() => runMenu(onrequestmove)}>Move to category…</button>
    <button
      type="button"
      role="menuitem"
      onclick={() => runMenu(() => void removeReposFromLibrary([repo.id]))}
    >
      Remove from library
    </button>
  </div>
{/if}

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

  .card.selected,
  .card.checked {
    background: var(--bg-hover);
    box-shadow: inset 2px 0 0 var(--accent);
  }

  .pick {
    display: flex;
    align-items: center;
    padding: 0 0.15rem 0 0.55rem;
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

  .name-row {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
    width: 100%;
  }

  .name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .badge {
    flex: 0 0 auto;
    font-size: 0.68rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.03em;
    border-radius: 999px;
    padding: 0.05rem 0.4rem;
    color: var(--bg);
    background: var(--muted);
  }

  .badge.clean {
    background: #4ade80;
  }

  .badge.dirty {
    background: #fbbf24;
  }

  .badge.ahead {
    background: var(--accent);
  }

  .badge.behind {
    background: #fb923c;
  }

  .badge.missing {
    background: var(--danger);
    color: #1a0808;
  }

  .badge.unknown {
    background: var(--border);
    color: var(--muted);
  }

  .menu {
    position: fixed;
    z-index: 40;
    min-width: 12rem;
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 0.25rem;
    display: flex;
    flex-direction: column;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
  }

  .menu button {
    border: none;
    border-radius: 6px;
    background: transparent;
    text-align: left;
    padding: 0.4em 0.55em;
  }

  .menu button:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .open-with {
    position: relative;
  }

  .open-with > button::after {
    content: "▸";
    float: right;
    opacity: 0.7;
  }

  .flyout {
    position: absolute;
    left: calc(100% + 0.15rem);
    top: 0;
    z-index: 41;
    min-width: 12rem;
    max-height: 18rem;
    overflow: auto;
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 0.25rem;
    display: flex;
    flex-direction: column;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
  }

  .flyout.left {
    left: auto;
    right: calc(100% + 0.15rem);
  }

  .flyout .empty {
    color: var(--muted);
    font-size: 0.85rem;
    padding: 0.4em 0.55em;
  }

  .meta {
    color: var(--muted);
    font-size: 0.8rem;
  }

  .remove-missing {
    align-self: center;
    margin: 0 0.55rem 0 0;
    padding: 0.15em 0.45em;
    font-size: 0.78rem;
    color: var(--danger);
    border: 1px solid var(--danger);
    background: transparent;
    white-space: nowrap;
  }

  .remove-missing:hover {
    background: #3b1515;
  }
</style>
