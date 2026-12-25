<script lang="ts">
  let {
    value = $bindable(""),
    placeholder = "Search repositories",
  }: { value?: string; placeholder?: string } = $props();
</script>

<input
  id="repo-search"
  class="search"
  type="search"
  bind:value
  {placeholder}
  aria-label="Search repositories"
/>

<style>
  .search {
    width: 100%;
    font: inherit;
    color: var(--text);
    background: var(--bg-elevated);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 0.4em 0.65em;
  }

  .search:focus {
    outline: 1px solid var(--accent);
    border-color: var(--accent);
  }
</style>
