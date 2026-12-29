<script lang="ts">
  import type { Snippet } from "svelte";
  let { title, hint, children }: { title: string; hint?: string; children?: Snippet } = $props();
</script>

<section>
  <h2>{title}</h2>
  {@render children?.()}
  {#if hint}<p>{hint}</p>{/if}
</section>

<style>
  section {
    min-width: 0;
  }
  h2 {
    margin-bottom: 7px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-2);
  }
  p {
    margin-top: 6px;
    font-size: 12px;
    line-height: 1.4;
    color: var(--text-2);
  }
</style>
