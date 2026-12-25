<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { checkGit, getSettings, setWorkspaceRoot, type GitCheck, type Settings } from "$lib/api";

  let { open: paneOpen = $bindable(false) }: { open?: boolean } = $props();

  let settings = $state<Settings | null>(null);
  let git = $state<GitCheck | null>(null);
  let errorMsg = $state<string | null>(null);
  let loading = $state(false);

  function messageOf(e: unknown): string {
    if (e && typeof e === "object" && "message" in e) {
      const msg = (e as { message: unknown }).message;
      if (typeof msg === "string") return msg;
    }
    return String(e);
  }

  async function refresh() {
    try {
      const [s, g] = await Promise.all([getSettings(), checkGit()]);
      settings = s;
      git = g;
      errorMsg = null;
    } catch (e) {
      errorMsg = messageOf(e);
    }
  }

  $effect(() => {
    if (paneOpen) {
      void refresh();
    }
  });

  async function chooseFolder() {
    const selected = await open({ directory: true, multiple: false });
    if (typeof selected !== "string" || selected === "") return;
    loading = true;
    try {
      settings = await setWorkspaceRoot(selected);
      errorMsg = null;
    } catch (e) {
      errorMsg = messageOf(e);
    } finally {
      loading = false;
    }
  }
</script>

{#if paneOpen}
  <aside class="pane" aria-label="Settings">
    <header>
      <h2>Settings</h2>
      <button type="button" onclick={() => (paneOpen = false)}>Close</button>
    </header>

    <section>
      <h3>Workspace</h3>
      <p class="path">{settings?.workspace_root ?? "No workspace selected"}</p>
      <button type="button" onclick={chooseFolder} disabled={loading}>Choose folder</button>
    </section>

    <section>
      <h3>Git</h3>
      {#if git?.present}
        <p>{git.version}</p>
      {:else if git}
        <p class="warn">Git not found. Install Git for Windows and restart.</p>
      {:else}
        <p class="muted">Checking Git…</p>
      {/if}
    </section>

    {#if errorMsg}
      <p class="warn">{errorMsg}</p>
    {/if}
  </aside>
{/if}

<style>
  .pane {
    position: fixed;
    top: 0;
    right: 0;
    width: min(360px, 100%);
    height: 100%;
    background: var(--bg-elevated);
    border-left: 1px solid var(--border);
    padding: 1rem 1.1rem;
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  h2,
  h3 {
    margin: 0;
    font-weight: 600;
  }

  h2 {
    font-size: 1.05rem;
  }

  h3 {
    font-size: 0.85rem;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    margin-bottom: 0.4rem;
  }

  .path {
    word-break: break-all;
    margin: 0 0 0.6rem;
  }

  .warn {
    color: var(--danger);
    margin: 0;
  }

  .muted {
    color: var(--muted);
    margin: 0;
  }
</style>
