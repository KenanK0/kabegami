<!--
  Asks why a wallpaper is banned (the same four reasons as the palette), then bans it.
-->
<script lang="ts">
  import { isLocal } from "../lib/i18n/format";
  import { i18n } from "../lib/i18n/index.svelte";

  let { onban }: { onban: (id: string, reason: string) => void } = $props();
  const t = $derived(i18n.t);

  let dialog = $state<HTMLDialogElement>();
  let target = $state<{ id: string; work: string } | null>(null);

  export function open(id: string, work: string) {
    target = { id, work };
    dialog?.showModal();
  }

  function choose(reason: string) {
    if (target) onban(target.id, reason);
    dialog?.close();
  }
</script>

<dialog bind:this={dialog} onclose={() => (target = null)} aria-labelledby="ban-title">
  {#if target}
    <h2 id="ban-title">{t.whyBan}</h2>
    <p class="soft hint"><span class="work-name">{target.work}</span>. {isLocal(target.id) ? t.banHintLocal : t.banHint}</p>
    <div class="reasons">
      {#each Object.keys(t.banReasons) as key (key)}
        <button class="button" onclick={() => choose(key)}>{t.banReasons[key]}</button>
      {/each}
    </div>
    <div class="end">
      <button class="button quiet" onclick={() => dialog?.close()}>{t.cancel}</button>
    </div>
  {/if}
</dialog>

<style>
  h2 {
    font-size: 15px;
  }
  .hint {
    margin: 4px 0 14px;
  }
  .hint .work-name {
    font-size: 15px;
    color: var(--ink);
  }
  .reasons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .end {
    display: flex;
    justify-content: flex-end;
    margin-top: 14px;
  }
</style>
