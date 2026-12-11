<!--
  Wallpapers as 16:9 thumbnails. Hovering (or focusing) one shows what can be done with it.
-->
<script lang="ts">
  import { i18n } from "../lib/i18n/index.svelte";
  import { longDate, size } from "../lib/i18n/format";
  import { ipc, thumbUrl } from "../lib/ipc";
  import type { PictureItem } from "../lib/types";
  import BanDialog from "./BanDialog.svelte";

  let { pictures, showWork = false }: { pictures: PictureItem[]; showWork?: boolean } = $props();
  const t = $derived(i18n.t);
  const lang = $derived(i18n.lang);
  let banDialog = $state<BanDialog>();
</script>

<BanDialog bind:this={banDialog} onban={(id, reason) => ipc.act({ action: "ban", id, reason })} />

<ul class="grid">
  {#each pictures as p (p.id)}
    <li class="item">
      <img src={thumbUrl(p.id)} alt="" loading="lazy" />
      {#if p.favourite}
        <svg class="mark" viewBox="0 0 16 16" aria-label={t.inFavourites}
          ><path d="M8 14s-5.5-3.3-5.5-7.2A3 3 0 0 1 8 5a3 3 0 0 1 5.5 1.8C13.5 10.7 8 14 8 14Z" /></svg
        >
      {/if}
      <div class="over">
        <p class="caption">
          {#if showWork}<span class="work-name">{p.work}</span><br />{/if}
          <span>{size(lang, p.width, p.height)}</span>
          <span class="dim">{longDate(lang, p.addedAt)}</span>
        </p>
        <div class="tools">
          <button
            class="tool"
            title={p.favourite ? t.unfavourite : t.favourite}
            aria-label={p.favourite ? t.unfavourite : t.favourite}
            aria-pressed={p.favourite}
            onclick={() => ipc.act({ action: "favourite", id: p.id, on: !p.favourite })}
          >
            <svg viewBox="0 0 16 16" class:on={p.favourite}
              ><path d="M8 14s-5.5-3.3-5.5-7.2A3 3 0 0 1 8 5a3 3 0 0 1 5.5 1.8C13.5 10.7 8 14 8 14Z" /></svg
            >
          </button>
          <button class="tool text" onclick={() => ipc.act({ action: "show", id: p.id })}>{t.showNow}</button>
          <button class="tool text" onclick={() => banDialog?.open(p.id, p.work)}>{t.ban}</button>
          <button
            class="tool"
            title={p.file ? t.openFile : t.openWallhaven}
            aria-label={p.file ? t.openFile : t.openWallhaven}
            onclick={() => ipc.act({ action: "open_page", id: p.id })}
          >
            <svg viewBox="0 0 16 16"><path d="M9 3h4v4M13 3 7.5 8.5M11 9.5V13H3V5h3.5" /></svg>
          </button>
        </div>
      </div>
    </li>
  {/each}
</ul>

<style>
  .grid {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(196px, 1fr));
    gap: 10px;
  }
  .item {
    position: relative;
    aspect-ratio: 16 / 9;
    border-radius: 4px;
    overflow: hidden;
    background: var(--raised);
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .mark {
    position: absolute;
    top: 7px;
    right: 7px;
    width: 15px;
    height: 15px;
    fill: #fff;
    filter: drop-shadow(0 1px 2px rgb(0 0 0 / 0.7));
  }
  .over {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding: 8px;
    background: linear-gradient(to top, rgb(0 0 0 / 0.78), rgb(0 0 0 / 0.05) 55%, rgb(0 0 0 / 0.35));
    color: #fff;
    opacity: 0;
    transition: opacity 120ms ease;
  }
  .item:hover .over,
  .item:focus-within .over {
    opacity: 1;
  }
  .caption {
    font-size: 12px;
    line-height: 1.35;
    text-shadow: 0 1px 2px rgb(0 0 0 / 0.6);
  }
  .caption .work-name {
    font-size: 15px;
  }
  .dim {
    opacity: 0.8;
    margin-left: 6px;
  }
  .tools {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .tool {
    display: grid;
    place-items: center;
    min-width: 26px;
    height: 26px;
    padding: 0 6px;
    border: 1px solid rgb(255 255 255 / 0.35);
    border-radius: 5px;
    background: rgb(0 0 0 / 0.35);
    color: #fff;
    font-size: 12px;
  }
  .tool:hover {
    background: rgb(0 0 0 / 0.6);
    border-color: #fff;
  }
  .tool svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
  }
  .tool svg.on {
    fill: #fff;
  }
</style>
