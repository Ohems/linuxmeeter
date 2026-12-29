<script lang="ts">
  /** A full-screen page over the mixer. */
  import type { Snippet } from "svelte";
  interface Props {
    title: string;
    close: () => void;
    children: Snippet;
  }
  let { title, close, children }: Props = $props();
</script>

<div class="sheet" role="dialog" aria-label={title}>
  <header>
    <h1>{title}</h1>
    <button class="done" onclick={close}>DONE</button>
  </header>
  <div class="body">
    <div class="columns">{@render children()}</div>
  </div>
</div>

<style>
  .sheet {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    left: 0;
    z-index: 35;
    display: flex;
    flex-direction: column;
    background: var(--bg-1);
    color: var(--text-1);
  }
  header {
    flex: none;
    display: flex;
    align-items: center;
    height: 46px;
    padding: 0 max(10px, env(safe-area-inset-right)) 0 max(14px, env(safe-area-inset-left));
    background: var(--bg-2);
    border-bottom: 1px solid var(--border-0);
  }
  h1 {
    flex: 1;
    min-width: 0;
    font-size: 16px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .done {
    height: 34px;
    padding: 0 14px;
    font: 600 12px var(--ui);
    color: var(--accent);
    background: var(--bg-3);
    border: 1px solid var(--border-1);
    border-radius: 4px;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    -webkit-overflow-scrolling: touch;
  }
  /* Two columns lying down, one upright. */
  .columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(290px, 1fr));
    grid-gap: 14px 22px;
    align-items: start;
    padding: 14px max(14px, env(safe-area-inset-right)) max(20px, env(safe-area-inset-bottom)) max(14px, env(safe-area-inset-left));
  }
</style>
