<script lang="ts">
  import {
    createCategory,
    deleteCategory,
    renameCategory,
    type Category,
  } from "$lib/api";
  import { app, loadCategories, moveRepoToCategory, REPO_DRAG_MIME } from "$lib/stores.svelte";

  type Node = Category & { children: Node[] };

  let expanded = $state<Record<string, boolean>>({});
  let errorMsg = $state<string | null>(null);
  let menu = $state<{ x: number; y: number; id: string | null } | null>(null);
  let draft = $state<{
    mode: "create" | "rename";
    parentId: string | null;
    id: string | null;
    name: string;
  } | null>(null);
  let submitting = $state(false);
  let dropTarget = $state<string | "__uncategorized__" | null>(null);

  const tree = $derived(buildTree(app.categories));

  function buildTree(cats: Category[]): Node[] {
    const byParent = new Map<string | null, Category[]>();
    for (const c of cats) {
      const list = byParent.get(c.parent_id) ?? [];
      list.push(c);
      byParent.set(c.parent_id, list);
    }
    function kids(pid: string | null): Node[] {
      return (byParent.get(pid) ?? []).map((c) => ({ ...c, children: kids(c.id) }));
    }
    return kids(null);
  }

  function messageOf(e: unknown): string {
    if (e && typeof e === "object" && "message" in e) {
      const msg = (e as { message: unknown }).message;
      if (typeof msg === "string") return msg;
    }
    return String(e);
  }

  function select(id: string | null) {
    app.selectedCategoryId = id;
    menu = null;
  }

  function isOpen(id: string): boolean {
    return expanded[id] !== false;
  }

  function toggle(id: string) {
    expanded[id] = expanded[id] === false;
  }

  function draftKey(e: KeyboardEvent) {
    if (e.key === "Enter") void submitDraft();
    if (e.key === "Escape") draft = null;
  }

  function renameFromMenu() {
    const id = menu?.id;
    if (!id) return;
    const cat = app.categories.find((c) => c.id === id);
    if (cat) startRename(cat.id, cat.name);
  }

  function openMenu(e: MouseEvent, id: string | null) {
    e.preventDefault();
    e.stopPropagation();
    menu = { x: e.clientX, y: e.clientY, id };
  }

  function closeMenu() {
    menu = null;
  }

  function focusDraft(node: HTMLInputElement) {
    queueMicrotask(() => node.focus());
  }

  function startCreate(parentId: string | null) {
    draft = { mode: "create", parentId, id: null, name: "" };
    if (parentId) expanded[parentId] = true;
    menu = null;
  }

  function startRename(id: string, name: string) {
    draft = { mode: "rename", parentId: null, id, name };
    menu = null;
  }

  async function submitDraft() {
    if (!draft || submitting) return;
    const name = draft.name.trim();
    if (!name) {
      draft = null;
      return;
    }
    submitting = true;
    errorMsg = null;
    try {
      if (draft.mode === "create") {
        await createCategory(draft.parentId, name);
      } else if (draft.id) {
        await renameCategory(draft.id, name);
      }
      await loadCategories();
      draft = null;
    } catch (e) {
      errorMsg = messageOf(e);
    } finally {
      submitting = false;
    }
  }

  async function remove(id: string) {
    menu = null;
    if (!confirm("Delete this category?")) return;
    errorMsg = null;
    try {
      await deleteCategory(id);
      if (app.selectedCategoryId === id) app.selectedCategoryId = null;
      await loadCategories();
    } catch (e) {
      errorMsg = messageOf(e);
    }
  }

  function onWindowClick(e: MouseEvent) {
    if (e.button === 0) menu = null;
  }

  function dropKey(id: string | null): string {
    return id ?? "__uncategorized__";
  }

  function isRepoDrag(e: DragEvent): boolean {
    const types = e.dataTransfer?.types;
    if (!types) return false;
    return Array.from(types).includes(REPO_DRAG_MIME) || Array.from(types).includes("text/plain");
  }

  function repoIdFrom(e: DragEvent): string | null {
    const dt = e.dataTransfer;
    if (!dt) return null;
    const id = dt.getData(REPO_DRAG_MIME) || dt.getData("text/plain");
    return id || null;
  }

  function onRowDragOver(e: DragEvent, id: string | null) {
    if (!isRepoDrag(e)) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
    dropTarget = dropKey(id);
  }

  function onRowDragLeave(e: DragEvent, id: string | null) {
    const next = e.relatedTarget;
    if (next instanceof Node && e.currentTarget instanceof Node && e.currentTarget.contains(next)) {
      return;
    }
    if (dropTarget === dropKey(id)) dropTarget = null;
  }

  async function onRowDrop(e: DragEvent, id: string | null) {
    e.preventDefault();
    dropTarget = null;
    const repoId = repoIdFrom(e);
    if (!repoId) return;
    errorMsg = null;
    try {
      await moveRepoToCategory(repoId, id);
    } catch (err) {
      errorMsg = messageOf(err);
    }
  }
</script>

<svelte:window onclick={onWindowClick} onkeydown={(e) => e.key === "Escape" && closeMenu()} />

<aside class="pane" aria-label="Categories">
  <header>
    <h2>Categories</h2>
    <button type="button" class="add" onclick={() => startCreate(null)}>New</button>
  </header>

  <ul class="tree">
    <li>
      <div
        class={[
          "row",
          { selected: app.selectedCategoryId === null, "drop-target": dropTarget === "__uncategorized__" },
        ]}
        role="group"
        oncontextmenu={(e) => openMenu(e, null)}
        ondragover={(e) => onRowDragOver(e, null)}
        ondragleave={(e) => onRowDragLeave(e, null)}
        ondrop={(e) => void onRowDrop(e, null)}
      >
        <span class="twist placeholder"></span>
        <button type="button" class="name" onclick={() => select(null)}>Uncategorized</button>
      </div>
    </li>

    {#snippet branch(nodes: Node[])}
      {#each nodes as n (n.id)}
        <li>
          <div
            class={["row", { selected: app.selectedCategoryId === n.id, "drop-target": dropTarget === n.id }]}
            style:--swatch={n.color ?? "transparent"}
            role="group"
            oncontextmenu={(e) => openMenu(e, n.id)}
            ondragover={(e) => onRowDragOver(e, n.id)}
            ondragleave={(e) => onRowDragLeave(e, n.id)}
            ondrop={(e) => void onRowDrop(e, n.id)}
          >
            {#if n.children.length}
              <button
                type="button"
                class="twist"
                aria-label={isOpen(n.id) ? "Collapse" : "Expand"}
                onclick={() => toggle(n.id)}
              >
                {isOpen(n.id) ? "▾" : "▸"}
              </button>
            {:else}
              <span class="twist placeholder"></span>
            {/if}
            <span class="swatch" aria-hidden="true"></span>
            {#if draft?.mode === "rename" && draft.id === n.id}
              <input
                class="inline"
                bind:value={draft.name}
                onkeydown={draftKey}
                onblur={() => void submitDraft()}
                {@attach focusDraft}
              />
            {:else}
              <button type="button" class="name" onclick={() => select(n.id)}>{n.name}</button>
            {/if}
          </div>
          {#if draft?.mode === "create" && draft.parentId === n.id}
            <ul class="tree">
              <li>
                <div class="row">
                  <span class="twist placeholder"></span>
                  <input
                    class="inline"
                    bind:value={draft.name}
                    placeholder="Name"
                    onkeydown={draftKey}
                    onblur={() => void submitDraft()}
                    {@attach focusDraft}
                  />
                </div>
              </li>
            </ul>
          {/if}
          {#if isOpen(n.id) && n.children.length}
            <ul class="tree">
              {@render branch(n.children)}
            </ul>
          {/if}
        </li>
      {/each}
    {/snippet}

    {@render branch(tree)}

    {#if draft?.mode === "create" && draft.parentId === null}
      <li>
        <div class="row">
          <span class="twist placeholder"></span>
          <input
            class="inline"
            bind:value={draft.name}
            placeholder="Name"
            onkeydown={draftKey}
            onblur={() => void submitDraft()}
            {@attach focusDraft}
          />
        </div>
      </li>
    {/if}
  </ul>

  {#if errorMsg || app.moveError}
    <p class="warn">{errorMsg ?? app.moveError}</p>
  {/if}
</aside>

{#if menu}
  <div
    class="menu"
    style:left="{menu.x}px"
    style:top="{menu.y}px"
    role="menu"
    tabindex="-1"
    onpointerdown={(e) => e.stopPropagation()}
  >
    {#if menu.id === null}
      <button type="button" role="menuitem" onclick={() => startCreate(null)}>New category</button>
    {:else}
      <button type="button" role="menuitem" onclick={() => startCreate(menu?.id ?? null)}>
        New subcategory
      </button>
      <button type="button" role="menuitem" onclick={renameFromMenu}>Rename</button>
      <button type="button" role="menuitem" class="danger" onclick={() => menu?.id && void remove(menu.id)}>
        Delete
      </button>
    {/if}
  </div>
{/if}

<style>
  .pane {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
    overflow: auto;
    border-right: 1px solid var(--border);
    background: var(--bg);
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.55rem 0.7rem;
    border-bottom: 1px solid var(--border);
  }

  h2 {
    margin: 0;
    font-size: 0.8rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }

  .add {
    padding: 0.2em 0.55em;
    font-size: 0.8rem;
  }

  .tree {
    list-style: none;
    margin: 0;
    padding: 0.35rem 0;
  }

  .tree .tree {
    padding: 0 0 0 0.85rem;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 0.15rem;
    padding: 0.15rem 0.5rem;
  }

  .row.selected {
    background: var(--bg-hover);
  }

  .row.drop-target {
    outline: 1px solid var(--accent);
    background: var(--bg-hover);
  }

  .row:hover {
    background: var(--bg-hover);
  }

  .twist {
    width: 1.2em;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--muted);
    line-height: 1;
  }

  .twist.placeholder {
    display: inline-block;
    width: 1.2em;
  }

  .swatch {
    width: 0.55rem;
    height: 0.55rem;
    border-radius: 50%;
    background: var(--swatch, transparent);
    flex-shrink: 0;
  }

  .name {
    flex: 1;
    text-align: left;
    border: none;
    background: transparent;
    padding: 0.15em 0.25em;
    border-radius: 4px;
  }

  .inline {
    flex: 1;
    font: inherit;
    color: var(--text);
    background: var(--bg-elevated);
    border: 1px solid var(--accent);
    border-radius: 4px;
    padding: 0.15em 0.35em;
  }

  .warn {
    color: var(--danger);
    margin: 0.4rem 0.7rem;
    font-size: 0.85rem;
  }

  .menu {
    position: fixed;
    z-index: 20;
    min-width: 160px;
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 0.25rem;
    display: flex;
    flex-direction: column;
  }

  .menu button {
    text-align: left;
    border: none;
    background: transparent;
    border-radius: 4px;
  }

  .menu button:hover {
    background: var(--bg-hover);
  }

  .menu .danger {
    color: var(--danger);
  }
</style>
