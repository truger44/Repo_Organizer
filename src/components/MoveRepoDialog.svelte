<script lang="ts">
  import { app, loadCategories, moveRepoToCategory } from "$lib/stores.svelte";
  import type { Category } from "$lib/types";

  let { repoId = $bindable(null) }: { repoId?: string | null } = $props();

  let categoryId = $state("");
  let errorMsg = $state<string | null>(null);
  let submitting = $state(false);

  const repo = $derived(app.repositories.find((r) => r.id === repoId) ?? null);

  $effect(() => {
    if (repoId) {
      categoryId = repo?.category_id ?? "";
      errorMsg = null;
      submitting = false;
      void loadCategories();
    }
  });

  function messageOf(e: unknown): string {
    if (e && typeof e === "object" && "message" in e) {
      const msg = (e as { message: unknown }).message;
      if (typeof msg === "string") return msg;
    }
    return String(e);
  }

  function categoryLabel(c: Category): string {
    const parts = [c.name];
    let pid = c.parent_id;
    while (pid) {
      const p = app.categories.find((x) => x.id === pid);
      if (!p) break;
      parts.unshift(p.name);
      pid = p.parent_id;
    }
    return parts.join(" / ");
  }

  function close() {
    if (submitting) return;
    repoId = null;
  }

  async function submit() {
    if (!repoId || submitting) return;
    submitting = true;
    errorMsg = null;
    try {
      await moveRepoToCategory(repoId, categoryId === "" ? null : categoryId);
      repoId = null;
    } catch (e) {
      errorMsg = messageOf(e);
    } finally {
      submitting = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") close();
    if (e.key === "Enter") void submit();
  }
</script>

{#if repoId}
  <div class="backdrop" role="presentation"></div>
  <div class="dialog" role="dialog" aria-labelledby="move-repo-title" tabindex="-1" onkeydown={onKey}>
    <header>
      <h2 id="move-repo-title">Move {repo?.name ?? "repository"}</h2>
      <button type="button" onclick={close} disabled={submitting}>Close</button>
    </header>

    <label>
      Category
      <select bind:value={categoryId} disabled={submitting}>
        <option value="">Uncategorized</option>
        {#each app.categories as c (c.id)}
          <option value={c.id}>{categoryLabel(c)}</option>
        {/each}
      </select>
    </label>

    <div class="actions">
      <button type="button" class="primary" onclick={() => void submit()} disabled={submitting}>
        Move
      </button>
      <button type="button" onclick={close} disabled={submitting}>Cancel</button>
    </div>

    {#if errorMsg}
      <p class="warn">{errorMsg}</p>
    {/if}
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.45);
    z-index: 20;
  }

  .dialog {
    position: fixed;
    z-index: 21;
    top: 12%;
    left: 50%;
    transform: translateX(-50%);
    width: min(480px, calc(100% - 2rem));
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 1rem 1.1rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  h2 {
    margin: 0;
    font-size: 1.05rem;
    font-weight: 600;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    color: var(--muted);
    font-size: 0.85rem;
  }

  select {
    font: inherit;
    color: var(--text);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 0.4em 0.55em;
  }

  .actions {
    display: flex;
    gap: 0.5rem;
  }

  .primary {
    border-color: var(--accent);
  }

  .warn {
    color: var(--danger);
    margin: 0;
  }
</style>
