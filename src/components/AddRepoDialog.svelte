<script lang="ts">
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { onDestroy } from "svelte";
  import { addRepository, cancelClone, type Category } from "$lib/api";
  import { stripGithubWebPrefix } from "$lib/githubInput";
  import { app, loadCategories, loadRepositories } from "$lib/stores.svelte";
  import type { CloneProgress } from "$lib/types";

  let { open = $bindable(false), cloning = $bindable(false) }: { open?: boolean; cloning?: boolean } =
    $props();

  let url = $state("");
  let categoryId = $state("");
  let log = $state("");
  let errorMsg = $state<string | null>(null);
  let unlisten: UnlistenFn | null = null;

  $effect(() => {
    if (open) {
      url = "";
      categoryId = "";
      log = "";
      errorMsg = null;
      cloning = false;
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

  async function ensureListen() {
    if (unlisten) return;
    unlisten = await listen<CloneProgress>("clone-progress", (e) => {
      log = log ? `${log}\n${e.payload.line}` : e.payload.line;
    });
  }

  onDestroy(() => {
    unlisten?.();
  });

  async function clone() {
    if (cloning) return;
    if (!app.settings?.workspace_root) {
      errorMsg = "Choose a workspace folder before adding repositories.";
      return;
    }
    const input = stripGithubWebPrefix(url);
    if (!input) return;
    url = input;
    errorMsg = null;
    cloning = true;
    log = "";
    await ensureListen();
    try {
      await addRepository(input, categoryId === "" ? null : categoryId);
      await loadRepositories();
      open = false;
    } catch (e) {
      errorMsg = messageOf(e);
    } finally {
      cloning = false;
    }
  }

  async function cancel() {
    try {
      await cancelClone();
    } catch (e) {
      errorMsg = messageOf(e);
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape" && !cloning) open = false;
  }

  function onPaste(e: ClipboardEvent) {
    const text = e.clipboardData?.getData("text");
    if (text == null) return;
    const stripped = stripGithubWebPrefix(text);
    if (stripped === text) return;
    e.preventDefault();
    const el = e.currentTarget;
    if (!(el instanceof HTMLInputElement)) {
      url = stripped;
      return;
    }
    const start = el.selectionStart ?? url.length;
    const end = el.selectionEnd ?? url.length;
    url = `${url.slice(0, start)}${stripped}${url.slice(end)}`;
  }
</script>

{#if open}
  <div class="backdrop" role="presentation"></div>
  <div class="dialog" role="dialog" aria-labelledby="add-repo-title" tabindex="-1" onkeydown={onKey}>
    <header>
      <h2 id="add-repo-title">Add repository</h2>
      <button type="button" onclick={() => (open = false)} disabled={cloning}>Close</button>
    </header>

    <label>
      GitHub URL or owner/repo
      <input
        bind:value={url}
        placeholder="owner/repo or github.com/owner/repo"
        disabled={cloning}
        onpaste={onPaste}
        onkeydown={(e) => e.key === "Enter" && void clone()}
      />
    </label>

    <label>
      Category
      <select bind:value={categoryId} disabled={cloning}>
        <option value="">Uncategorized</option>
        {#each app.categories as c (c.id)}
          <option value={c.id}>{categoryLabel(c)}</option>
        {/each}
      </select>
    </label>

    <div class="actions">
      <button type="button" class="primary" onclick={() => void clone()} disabled={cloning || !url.trim()}>
        Clone
      </button>
      <button type="button" onclick={() => void cancel()} disabled={!cloning}>Cancel</button>
    </div>

    {#if log}
      <pre class="log">{log}</pre>
    {/if}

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

  input,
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

  .log {
    margin: 0;
    max-height: 10rem;
    overflow: auto;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 0.5rem 0.6rem;
    font-size: 0.75rem;
    white-space: pre-wrap;
    word-break: break-all;
  }

  .warn {
    color: var(--danger);
    margin: 0;
  }
</style>
