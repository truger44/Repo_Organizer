<script lang="ts">
  import RepoCard from "./RepoCard.svelte";
  import { categoryPath, filterRepos } from "$lib/filterRepos";
  import { app, openRepoTerminal, selectRepository } from "$lib/stores.svelte";
  import type { Category, Repository } from "$lib/types";

  let { onrequestmove }: { onrequestmove: (id: string) => void } = $props();

  const VIRTUALIZE_AT = 60;
  const OVERSCAN = 8;
  const GROUP_H = 32;
  const CARD_H = 68;

  type GroupRow = { kind: "group"; key: string; title: string; categoryId: string | null };
  type RepoRow = { kind: "repo"; repo: Repository };
  type Row = GroupRow | RepoRow;

  let collapsed = $state<Record<string, boolean>>({});
  let scrollTop = $state(0);
  let viewportH = $state(400);

  const filtered = $derived(filterRepos(app.repositories, app.searchQuery, app.categories));
  const rows = $derived(buildRows(filtered, app.categories, collapsed));
  const virtualize = $derived(filtered.length > VIRTUALIZE_AT);
  const windowed = $derived(
    virtualize ? sliceRows(rows, scrollTop, viewportH) : { start: 0, end: rows.length, padTop: 0, padBottom: 0 },
  );
  const visible = $derived(rows.slice(windowed.start, windowed.end));

  function groupKey(categoryId: string | null): string {
    return categoryId ?? "__uncategorized__";
  }

  function orderedCategoryIds(categories: Category[]): (string | null)[] {
    const ids: (string | null)[] = [null];
    function walk(parentId: string | null) {
      for (const c of categories.filter((x) => x.parent_id === parentId)) {
        ids.push(c.id);
        walk(c.id);
      }
    }
    walk(null);
    return ids;
  }

  function buildRows(
    repos: Repository[],
    categories: Category[],
    collapsedMap: Record<string, boolean>,
  ): Row[] {
    const byCat = new Map<string | null, Repository[]>();
    for (const r of repos) {
      const list = byCat.get(r.category_id) ?? [];
      list.push(r);
      byCat.set(r.category_id, list);
    }
    const out: Row[] = [];
    for (const cid of orderedCategoryIds(categories)) {
      const list = byCat.get(cid);
      if (!list?.length) continue;
      const key = groupKey(cid);
      out.push({
        kind: "group",
        key,
        categoryId: cid,
        title: categoryPath(categories, cid),
      });
      if (!collapsedMap[key]) {
        for (const repo of list) {
          out.push({ kind: "repo", repo });
        }
      }
    }
    return out;
  }

  function rowHeight(row: Row): number {
    return row.kind === "group" ? GROUP_H : CARD_H;
  }

  function sliceRows(all: Row[], top: number, viewH: number) {
    const heights = all.map(rowHeight);
    let acc = 0;
    let start = 0;
    while (start < all.length && acc + heights[start] < top) {
      acc += heights[start];
      start += 1;
    }
    start = Math.max(0, start - OVERSCAN);
    let padTop = 0;
    for (let i = 0; i < start; i++) padTop += heights[i];
    let end = start;
    let covered = padTop;
    const limit = top + viewH;
    while (end < all.length && covered < limit) {
      covered += heights[end];
      end += 1;
    }
    end = Math.min(all.length, end + OVERSCAN);
    let padBottom = 0;
    for (let i = end; i < all.length; i++) padBottom += heights[i];
    return { start, end, padTop, padBottom };
  }

  function toggle(key: string) {
    collapsed[key] = !collapsed[key];
  }

  function onScroll(e: Event) {
    const el = e.currentTarget as HTMLElement;
    scrollTop = el.scrollTop;
  }
</script>

<div
  class="list"
  bind:clientHeight={viewportH}
  onscroll={onScroll}
  role="list"
  aria-label="Repositories"
>
  {#if virtualize}
    <div class="spacer" style:height="{windowed.padTop}px"></div>
  {/if}

  {#each visible as row (row.kind === "group" ? row.key : row.repo.id)}
    {#if row.kind === "group"}
      <button
        type="button"
        class="group"
        style:height="{GROUP_H}px"
        aria-expanded={!collapsed[row.key]}
        onclick={() => toggle(row.key)}
      >
        <span class="twist">{collapsed[row.key] ? "▸" : "▾"}</span>
        <span class="title">{row.title}</span>
      </button>
    {:else}
      <div class="item" style:min-height="{CARD_H}px" role="listitem">
        <RepoCard
          repo={row.repo}
          onclick={() => void selectRepository(row.repo.id)}
          ondblclick={() => {
            if (!row.repo.path_exists) return;
            void openRepoTerminal(row.repo.id);
          }}
          onrequestmove={() => onrequestmove(row.repo.id)}
        />
      </div>
    {/if}
  {/each}

  {#if virtualize}
    <div class="spacer" style:height="{windowed.padBottom}px"></div>
  {/if}

  {#if filtered.length === 0}
    <p class="empty">
      {#if !app.settings?.workspace_root}
        Choose a workspace folder before adding repositories.
      {:else if app.repositories.length === 0}
        No repositories yet. Add one with + Add or F4.
      {:else}
        No repositories match this search.
      {/if}
    </p>
  {/if}
</div>

<style>
  .list {
    flex: 1;
    min-height: 0;
    overflow: auto;
    background: var(--bg);
  }

  .spacer {
    pointer-events: none;
  }

  .group {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    width: 100%;
    border: none;
    border-radius: 0;
    border-bottom: 1px solid var(--border);
    background: var(--bg-elevated);
    padding: 0 0.55rem;
    text-align: left;
    font-size: 0.78rem;
    font-weight: 600;
    letter-spacing: 0.02em;
    text-transform: uppercase;
    color: var(--muted);
  }

  .twist {
    width: 1em;
    color: var(--muted);
  }

  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .empty {
    color: var(--muted);
    margin: 0.8rem 0.7rem;
    font-size: 0.9rem;
  }
</style>
