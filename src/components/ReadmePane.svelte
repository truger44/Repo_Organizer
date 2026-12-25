<script lang="ts">
  import DOMPurify from "isomorphic-dompurify";
  import { marked } from "marked";
  import { app, checkRepoUpdate, openRepoTerminal } from "$lib/stores.svelte";

  const html = $derived(app.readme ? sanitize(app.readme) : "");
  const selected = $derived(app.repositories.find((r) => r.id === app.selectedRepoId) ?? null);
  const markdownFontSize = $derived(`${app.settings?.markdown_font_size ?? 14}px`);

  const updating = $derived(selected != null && app.updateBusyId === selected.id);

  async function openTerm() {
    if (!selected) return;
    await openRepoTerminal(selected.id);
  }

  async function checkUpdate() {
    if (!selected) return;
    await checkRepoUpdate(selected.id);
  }

  function sanitize(md: string): string {
    const raw = marked.parse(md, { async: false }) as string;
    return DOMPurify.sanitize(raw, { FORBID_TAGS: ["img"] });
  }

  function trapLinks(e: MouseEvent) {
    const el = e.target;
    if (!(el instanceof Element)) return;
    const a = el.closest("a");
    if (!a) return;
    e.preventDefault();
  }
</script>

<section class="pane" aria-label="README">
  {#if app.selectedRepoId}
    <div class="toolbar">
      <button type="button" onclick={() => void openTerm()} disabled={!selected?.path_exists}>
        Open Terminal
      </button>
      <button
        type="button"
        onclick={() => void checkUpdate()}
        disabled={!selected?.path_exists || updating}
      >
        {updating ? "Checking…" : "Check for update"}
      </button>
    </div>
    {#if app.terminalError}
      <p class="warn">{app.terminalError}</p>
    {/if}
    {#if app.actionError}
      <p class="warn">{app.actionError}</p>
    {/if}
    {#if app.updateMessage}
      <p class="note">{app.updateMessage}</p>
    {/if}
  {/if}
  {#if !app.selectedRepoId}
    <p class="empty">Select a repository to preview its README.</p>
  {:else if app.readmeLoading}
    <p class="empty">Loading README…</p>
  {:else if app.readme == null}
    <p class="empty">No README.md found.</p>
  {:else}
    <div
      class="prose"
      style:--readme-font-size={markdownFontSize}
      onclick={trapLinks}
      onauxclick={trapLinks}
    >{@html html}</div>
  {/if}
</section>

<style>
  .pane {
    min-width: 0;
    min-height: 0;
    height: 100%;
    overflow: auto;
    padding: 1rem 1.15rem 1.5rem;
    background: var(--bg);
  }

  .toolbar {
    display: flex;
    gap: 0.5rem;
    margin-bottom: 0.75rem;
  }

  .warn {
    color: var(--danger);
    margin: 0 0 0.75rem;
  }

  .note {
    color: var(--muted);
    margin: 0 0 0.75rem;
  }

  .empty {
    color: var(--muted);
    margin: 0;
  }

  .prose {
    max-width: 48rem;
    line-height: 1.6;
    font-size: var(--readme-font-size, 14px);
  }

  .prose :global(h1),
  .prose :global(h2),
  .prose :global(h3) {
    line-height: 1.25;
    margin: 1.1em 0 0.4em;
    font-weight: 650;
  }

  .prose :global(h1) {
    font-size: 1.45em;
    margin-top: 0;
  }

  .prose :global(h2) {
    font-size: 1.2em;
  }

  .prose :global(h3) {
    font-size: 1.05em;
  }

  .prose :global(p),
  .prose :global(ul),
  .prose :global(ol),
  .prose :global(blockquote) {
    margin: 0.7em 0;
  }

  .prose :global(a) {
    color: var(--accent);
  }

  .prose :global(code) {
    font-family: ui-monospace, "Cascadia Code", Consolas, monospace;
    font-size: 0.9em;
    background: var(--bg-elevated);
    padding: 0.1em 0.3em;
    border-radius: 4px;
  }

  .prose :global(pre) {
    overflow: auto;
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 0.75rem 0.9rem;
  }

  .prose :global(pre code) {
    background: none;
    padding: 0;
  }

  .prose :global(blockquote) {
    border-left: 3px solid var(--border);
    padding-left: 0.8rem;
    color: var(--muted);
  }

  .prose :global(table) {
    border-collapse: collapse;
    width: 100%;
  }

  .prose :global(th),
  .prose :global(td) {
    border: 1px solid var(--border);
    padding: 0.3em 0.5em;
  }
</style>
