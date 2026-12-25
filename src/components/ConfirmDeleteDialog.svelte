<script lang="ts">
  import { app, deleteReposFromDisk, removeReposFromLibrary } from "$lib/stores.svelte";

  let { open = $bindable(false) }: { open?: boolean } = $props();

  let errorMsg = $state<string | null>(null);
  let submitting = $state(false);

  const ids = $derived(app.selectedIds);
  const n = $derived(ids.length);

  $effect(() => {
    if (open) {
      errorMsg = null;
      submitting = false;
    }
  });

  function close() {
    if (submitting) return;
    open = false;
  }

  async function run(action: (ids: string[]) => Promise<string[]>) {
    if (!n || submitting) return;
    submitting = true;
    errorMsg = null;
    try {
      await action([...ids]);
      open = false;
    } catch (e) {
      errorMsg = app.deleteError ?? (e instanceof Error ? e.message : String(e));
    } finally {
      submitting = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") close();
  }
</script>

{#if open}
  <div class="backdrop" role="presentation"></div>
  <div
    class="dialog"
    role="dialog"
    aria-labelledby="confirm-delete-title"
    tabindex="-1"
    onkeydown={onKey}
  >
    <header>
      <h2 id="confirm-delete-title">Remove {n} repositories</h2>
      <button type="button" onclick={close} disabled={submitting}>Close</button>
    </header>

    <div class="actions">
      <button
        type="button"
        class="primary"
        onclick={() => void run(removeReposFromLibrary)}
        disabled={submitting || n === 0}
      >
        Remove from library
      </button>
      <button
        type="button"
        class="danger"
        onclick={() => void run(deleteReposFromDisk)}
        disabled={submitting || n === 0}
      >
        Move folders to Recycle Bin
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

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .primary {
    border-color: var(--accent);
  }

  .danger {
    border-color: var(--danger);
    color: var(--danger);
  }

  .warn {
    color: var(--danger);
    margin: 0;
  }
</style>
