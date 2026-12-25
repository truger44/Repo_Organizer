<script lang="ts">
  import {
    addEditorFromPath,
    applyAppearingPosition,
    applyMarkdownFontSize,
    applyPreferredTerminal,
    app,
    chooseEditorBinary,
    chooseWorkspaceFolder,
    loadApp,
    loadCustomEditors,
    loadEditors,
    removeEditor,
    type AppearingPosition,
  } from "$lib/stores.svelte";

  let { open: paneOpen = $bindable(false) }: { open?: boolean } = $props();

  let errorMsg = $state<string | null>(null);
  let loading = $state(false);
  let terminalDraft = $state("");
  let fontSizeDraft = $state(14);
  let appearingDraft = $state<AppearingPosition>("centered");
  let savingFont = $state(false);
  let savingAppearing = $state(false);
  let fontSaveTimer: ReturnType<typeof setTimeout> | null = null;
  let fontSaveSeq = 0;

  function messageOf(e: unknown): string {
    if (e && typeof e === "object" && "message" in e) {
      const msg = (e as { message: unknown }).message;
      if (typeof msg === "string") return msg;
    }
    return String(e);
  }

  $effect(() => {
    if (paneOpen) {
      void loadApp().then(() => {
        terminalDraft = app.settings?.preferred_terminal ?? "";
        fontSizeDraft = app.settings?.markdown_font_size ?? 14;
        appearingDraft = app.settings?.appearing_position ?? "centered";
      });
      void loadEditors().catch((e) => {
        errorMsg = messageOf(e);
      });
      void loadCustomEditors().catch((e) => {
        errorMsg = messageOf(e);
      });
    }
  });

  function onFontInput(e: Event) {
    const el = e.currentTarget;
    if (!(el instanceof HTMLInputElement)) return;
    fontSizeDraft = Number(el.value);
    if (app.settings) {
      app.settings = { ...app.settings, markdown_font_size: fontSizeDraft };
    }
    if (fontSaveTimer) clearTimeout(fontSaveTimer);
    fontSaveTimer = setTimeout(() => void saveFontSize(), 150);
  }

  async function onAppearingChange(e: Event) {
    const el = e.currentTarget;
    if (!(el instanceof HTMLSelectElement)) return;
    const next = el.value;
    if (next !== "left" && next !== "centered" && next !== "right") return;
    appearingDraft = next;
    if (app.settings) {
      app.settings = { ...app.settings, appearing_position: next };
    }
    savingAppearing = true;
    try {
      await applyAppearingPosition(next);
      errorMsg = null;
    } catch (err) {
      errorMsg = messageOf(err);
    } finally {
      savingAppearing = false;
    }
  }

  async function saveFontSize() {
    const seq = ++fontSaveSeq;
    const size = fontSizeDraft;
    savingFont = true;
    try {
      await applyMarkdownFontSize(size);
      if (seq !== fontSaveSeq) return;
      errorMsg = null;
    } catch (e) {
      if (seq !== fontSaveSeq) return;
      errorMsg = messageOf(e);
    } finally {
      if (seq === fontSaveSeq) savingFont = false;
    }
  }

  async function saveTerminal() {
    loading = true;
    try {
      await applyPreferredTerminal(terminalDraft.trim());
      errorMsg = null;
    } catch (e) {
      errorMsg = messageOf(e);
    } finally {
      loading = false;
    }
  }

  async function chooseFolder() {
    loading = true;
    try {
      await chooseWorkspaceFolder();
      errorMsg = null;
    } catch (e) {
      errorMsg = messageOf(e);
    } finally {
      loading = false;
    }
  }

  const detectedEditors = $derived(app.editors.filter((e) => e.source === "catalog"));

  async function browseEditor() {
    loading = true;
    try {
      const path = await chooseEditorBinary();
      if (!path) return;
      await addEditorFromPath(path);
      errorMsg = null;
    } catch (e) {
      errorMsg = messageOf(e);
    } finally {
      loading = false;
    }
  }

  async function removeCustom(id: string) {
    loading = true;
    try {
      await removeEditor(id);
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
      <p class="path">{app.settings?.workspace_root ?? "No workspace selected"}</p>
      <button type="button" onclick={chooseFolder} disabled={loading}>Choose folder</button>
    </section>

    <section>
      <h3>Appearing position</h3>
      <p class="hint">Where the window is placed on the screen when the app opens.</p>
      <select
        id="appearing-position"
        aria-label="Appearing position"
        value={appearingDraft}
        disabled={loading || savingAppearing}
        onchange={onAppearingChange}
      >
        <option value="left">Left</option>
        <option value="centered">Centered</option>
        <option value="right">Right</option>
      </select>
    </section>

    <section>
      <h3>Markdown text size</h3>
      <p class="hint">Scales README preview text. Default is 14px.</p>
      <div class="font-row">
        <input
          id="markdown-font-size"
          type="range"
          min="12"
          max="28"
          step="1"
          value={fontSizeDraft}
          disabled={loading}
          oninput={onFontInput}
        />
        <label for="markdown-font-size">{fontSizeDraft}px</label>
      </div>
    </section>

    <section>
      <h3>Editors</h3>
      <p class="hint">
        Right-click a repo and use Open with. Only installed IDEs are listed. Browse to add any
        .exe.
      </p>
      {#if app.editorsLoading && detectedEditors.length === 0 && app.customEditors.length === 0}
        <p class="muted">Looking for installed editors…</p>
      {:else}
        {#if detectedEditors.length > 0}
          <p class="sub">Installed</p>
          <ul class="editor-list">
            {#each detectedEditors as editor (editor.id)}
              <li>
                <span class="editor-name">{editor.name}</span>
                <span class="editor-path">{editor.path}</span>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="muted">No catalog IDEs found on PATH or in usual install folders.</p>
        {/if}
        <p class="sub">Custom</p>
        {#if app.customEditors.length === 0}
          <p class="muted">None yet.</p>
        {:else}
          <ul class="editor-list">
            {#each app.customEditors as editor (editor.id)}
              <li>
                <span class="editor-name">{editor.name}</span>
                <span class={["editor-path", { missing: editor.missing }]}>
                  {editor.missing ? "Missing: " : ""}{editor.path}
                </span>
                <button
                  type="button"
                  class="remove-ed"
                  disabled={loading}
                  onclick={() => void removeCustom(editor.id)}>Remove</button
                >
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
      <button type="button" onclick={() => void browseEditor()} disabled={loading}>Browse…</button>
    </section>

    <section>
      <h3>Terminal</h3>
      <p class="hint">
        Leave empty to auto-pick Windows Terminal, then PowerShell, then cmd. Use the
        <code>{"{path}"}</code> token for the repo folder (whitespace-separated, no shell). If
        <code>{"{path}"}</code> is omitted, the app adds <code>-d</code> and sets the working
        directory.
      </p>
      <input
        id="preferred-terminal"
        type="text"
        bind:value={terminalDraft}
        placeholder={"wt.exe -d {path}"}
        disabled={loading}
      />
      <button type="button" onclick={() => void saveTerminal()} disabled={loading}>Save</button>
    </section>

    <section>
      <h3>Git</h3>
      {#if app.git?.present}
        <p>{app.git.version}</p>
      {:else if app.git}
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
    overflow: auto;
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

  .hint {
    color: var(--muted);
    font-size: 0.85rem;
    margin: 0 0 0.5rem;
  }

  input[type="text"],
  select {
    width: 100%;
    font: inherit;
    color: var(--text);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 0.4em 0.55em;
    margin-bottom: 0.5rem;
  }



  .font-row {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }

  .font-row input[type="range"] {
    flex: 1;
    margin: 0;
  }

  .font-row label {
    min-width: 3.2em;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .warn {
    color: var(--danger);
    margin: 0;
  }

  .muted {
    color: var(--muted);
    margin: 0;
  }

  .sub {
    margin: 0.7rem 0 0.3rem;
    font-size: 0.75rem;
    color: var(--muted);
  }

  .editor-list {
    list-style: none;
    margin: 0 0 0.6rem;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }

  .editor-list li {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0.15rem 0.5rem;
  }

  .editor-name {
    font-size: 0.9rem;
  }

  .editor-path {
    grid-column: 1 / -1;
    font-size: 0.75rem;
    color: var(--muted);
    word-break: break-all;
  }

  .editor-path.missing {
    color: var(--danger);
  }

  .remove-ed {
    grid-row: 1;
    grid-column: 2;
    padding: 0.15em 0.45em;
    font-size: 0.75rem;
  }
</style>
