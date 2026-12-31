<script lang="ts">
  import type { Snippet } from "svelte";
  import ToolIcon from "./ToolIcon.svelte";

  let { title, context, icon, close, width, children }: {
    title: string; context: string; icon: "apps" | "fx";
    close: () => void; width?: string; children: Snippet;
  } = $props();

  function show(node: HTMLDialogElement) {
    node.showModal();
    node.querySelector<HTMLElement>("[data-initial]")?.focus();
    return { destroy: () => node.close() };
  }
</script>

<dialog class="panel" aria-label={title} use:show onclose={close} style:width={width ?? "min(708px, 100vw - 24px)"}
  onpointerdown={(e) => { if (e.target === e.currentTarget) e.currentTarget.close(); }}>
  <header>
    <ToolIcon name={icon} size={17} />
    <h2>{title}</h2>
    <span title={context}>{context}</span>
    <button class="tool-close" aria-label="Close {title}" onclick={close}><ToolIcon name="close" /></button>
  </header>
  {@render children()}
</dialog>

<style>
  dialog::backdrop { background: rgba(5, 6, 9, .72); }
  dialog {
    margin: auto;
    max-width: none;
    max-height: calc(100vh - 24px);
    overflow: hidden;
    background: var(--bg-2);
    color: var(--text-1);
    border: 1px solid var(--border-1);
    border-radius: 7px;
    box-shadow: 0 14px 54px #0009, inset 0 1px var(--hl-top);
    animation: rise-in .16s ease-out;
  }
  dialog[open] { display: flex; flex-direction: column; }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--accent);
    padding: 0 12px 0 16px;
    min-height: 44px;
    background: var(--bg-1);
    border-bottom: 1px solid var(--border-1);
  }
  h2 { color: var(--text-1); font-size: 12px; letter-spacing: .1em; text-transform: uppercase; white-space: nowrap; }
  header span { padding-left: 10px; border-left: 1px solid var(--border-1); color: var(--text-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; }
</style>
