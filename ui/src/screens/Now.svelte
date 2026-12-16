<!--
  Now: the user's screens drawn to scale, as they sit on the desk, each with its wallpaper and
  its museum label; then when the next change comes and how the downloads go.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "../lib/app.svelte";
  import { i18n } from "../lib/i18n/index.svelte";
  import { countdown, longDate, size, when } from "../lib/i18n/format";
  import { imageUrl, ipc } from "../lib/ipc";
  import { commandKey, undoKeys } from "../lib/platform";
  import BanDialog from "../components/BanDialog.svelte";
  import type { ScreenView } from "../lib/types";

  const t = $derived(i18n.t);
  const lang = $derived(i18n.lang);
  const view = $derived(app.view);
  const screens = $derived(view?.screens ?? []);

  let now = $state(Date.now());
  let width = $state(900);
  let banDialog = $state<BanDialog>();

  onMount(() => {
    const timer = setInterval(() => (now = Date.now()), 250);
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || document.querySelector("dialog[open]")) return;
      if (commandKey(e) && e.key.toLowerCase() === "z") return void ipc.act({ action: "undo_ban" });
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      if (e.key === "ArrowRight") ipc.act({ action: "next" });
      else if (e.key === "ArrowLeft") ipc.act({ action: "previous" });
      else if (e.key.toLowerCase() === "f" && main?.picture)
        ipc.act({ action: "favourite", id: main.picture.id, on: !main.picture.favourite });
      else if (e.key.toLowerCase() === "b" && main?.picture) banDialog?.open(main.picture.id, main.picture.work);
    };
    window.addEventListener("keydown", onKey);
    return () => {
      clearInterval(timer);
      window.removeEventListener("keydown", onKey);
    };
  });

  const main = $derived(screens.find((s) => s.picture) ?? screens[0] ?? null);

  /** The screens' layout, scaled into the page's width and a sensible height. */
  const layout = $derived.by(() => {
    if (screens.length === 0) return null;
    const left = Math.min(...screens.map((s) => s.x));
    const top = Math.min(...screens.map((s) => s.y));
    const right = Math.max(...screens.map((s) => s.x + s.width));
    const bottom = Math.max(...screens.map((s) => s.y + s.height));
    const gap = 14;
    const scale = Math.min(
      (width - gap * (screens.length - 1)) / (right - left),
      (screens.length > 1 ? 300 : 380) / (bottom - top),
    );
    // A gap between screens that touch, so each reads as its own object.
    const order = [...screens].sort((a, b) => a.x - b.x);
    const rects = order.map((s, i) => ({
      screen: s,
      n: screens.indexOf(s) + 1,
      x: Math.round((s.x - left) * scale) + i * gap,
      y: Math.round((s.y - top) * scale),
      w: Math.round(s.width * scale),
      h: Math.round(s.height * scale),
    }));
    const stacked = rects.some((a, i) => rects.some((b, j) => i < j && a.x < b.x + b.w && b.x < a.x + a.w));
    return {
      rects,
      stacked,
      width: Math.max(...rects.map((r) => r.x + r.w)),
      height: Math.max(...rects.map((r) => r.y + r.h)),
    };
  });

  const nextIn = $derived(view?.nextChangeAt != null ? view.nextChangeAt - now : null);
  const progress = $derived(
    view?.nextChangeAt != null && view.intervalMinutes > 0
      ? 1 - Math.min(1, Math.max(0, (view.nextChangeAt - now) / (view.intervalMinutes * 60_000)))
      : 0,
  );

  const pending = $derived(view?.pendingBan ?? null);
  const pendingLeft = $derived(pending ? Math.max(0, Math.ceil((pending.endsAt - now) / 1000)) : 0);

  const fetch = $derived(view?.fetch ?? null);
  const summary = $derived(
    fetch ? [t.newOnes(fetch.downloaded), fetch.refused ? t.refusedOnes(fetch.refused) : null].filter(Boolean).join(", ") : "",
  );

  function label(s: ScreenView) {
    const p = s.picture!;
    return {
      meta: p.file
        ? [p.file, size(lang, p.width, p.height)].filter(Boolean).join(", ")
        : t.wallhavenLine(p.id, size(lang, p.width, p.height)),
      note: p.favourite ? t.inFavourites : t.addedOn(longDate(lang, p.addedAt)),
    };
  }
</script>

<BanDialog bind:this={banDialog} onban={(id, reason) => ipc.act({ action: "ban", id, reason })} />

<section class="now" bind:clientWidth={width}>
  {#if !view}
    <p class="soft">…</p>
  {:else if view.empty}
    <div class="empty">
      <h1>{t.emptyTitle}</h1>
      <p class="soft">{t.emptyHint}</p>
      {#if fetch?.running}
        <p>{fetch.work ? t.downloading(fetch.work) : t.downloadStarting}</p>
      {:else}
        <button class="button primary" onclick={() => ipc.act({ action: "download_now" })}>{t.downloadNow}</button>
      {/if}
    </div>
  {:else if layout}
    <div class="desk" style:height="{layout.height}px" style:width="{layout.width}px">
      {#each layout.rects as r (r.screen.id)}
        <figure class="screen" style:left="{r.x}px" style:top="{r.y}px" style:width="{r.w}px" style:height="{r.h}px">
          {#if r.screen.picture}
            {#key r.screen.picture.id}
              <img class="develop" src={imageUrl(r.screen.picture.id)} alt={r.screen.picture.work} />
            {/key}
          {:else}
            <span class="soft nothing">{t.noPictureHere}</span>
          {/if}
          {#if view.busy}<span class="busy" aria-hidden="true"></span>{/if}
        </figure>
      {/each}
    </div>

    <div class="labels" class:stacked={layout.stacked} style:width="{layout.width}px">
      {#each layout.rects as r (r.screen.id)}
        {@const p = r.screen.picture}
        <article class="label" style:left={layout.stacked ? null : `${r.x}px`} style:width={layout.stacked ? null : `${r.w}px`}>
          {#if layout.rects.length > 1}
            <p class="which soft">{t.screenN(r.n, layout.rects.length)}</p>
          {/if}
          {#if p}
            {@const l = label(r.screen)}
            <h2 class="work-name title">{p.work}</h2>
            <p class="soft meta">{l.meta}</p>
            {#if p.uploader}<p class="soft">{t.uploadedBy(p.uploader)}</p>{/if}
            <p class="soft">{l.note}</p>
            <div class="actions">
              <button
                class="button"
                aria-pressed={p.favourite}
                onclick={() => ipc.act({ action: "favourite", id: p.id, on: !p.favourite })}
              >
                <svg viewBox="0 0 16 16" aria-hidden="true" class="heart" class:on={p.favourite}
                  ><path d="M8 14s-5.5-3.3-5.5-7.2A3 3 0 0 1 8 5a3 3 0 0 1 5.5 1.8C13.5 10.7 8 14 8 14Z" /></svg
                >
                {p.favourite ? t.unfavourite : t.favourite}
                {#if r.screen === main}<kbd>F</kbd>{/if}
              </button>
              <button class="button" onclick={() => banDialog?.open(p.id, p.work)}>
                {t.ban}
                {#if r.screen === main}<kbd>B</kbd>{/if}
              </button>
              <button class="button quiet" onclick={() => ipc.act({ action: "open_page", id: p.id })}>
                {p.file ? t.openFile : t.openWallhaven}
              </button>
            </div>
          {/if}
        </article>
      {/each}
    </div>
  {/if}

  {#if view && !view.empty}
    <div class="status">
      {#if pending}
        <div class="note" role="status">
          <span>{t.banned(pendingLeft)}</span>
          <button class="button" onclick={() => ipc.act({ action: "undo_ban" })}>{t.undo} {#each undoKeys as k (k)}<kbd>{k}</kbd>{/each}</button>
        </div>
      {/if}

      <div class="rhythm">
        <button class="button" onclick={() => ipc.act({ action: "previous" })} aria-label={t.previous}>
          <kbd>←</kbd>
          {t.previous}
        </button>
        <div class="clock">
          <p>
            {#if view.busy}
              {t.changing}
            {:else if view.paused}
              {t.rotationPaused}
            {:else if nextIn != null}
              {t.nextChangeIn(countdown(nextIn))}
            {:else}
              {t.locked}
            {/if}
          </p>
          <div class="bar" aria-hidden="true"><span style:transform="scaleX({view.paused ? 0 : progress})"></span></div>
        </div>
        <button class="button" onclick={() => ipc.act({ action: "next" })} aria-label={t.next}>
          {t.next}
          <kbd>→</kbd>
        </button>
      </div>

      <div class="downloads">
        {#if fetch?.running}
          <p>
            {fetch.work ? t.downloading(fetch.work) : t.downloadStarting}
            <span class="soft">{t.worksProgress(fetch.worksDone, fetch.worksTotal)}, {summary}.</span>
          </p>
          <button class="button quiet" onclick={() => ipc.act({ action: "cancel_download" })}>{t.stop}</button>
        {:else}
          <p class="soft">
            {#if fetch?.stopped}
              {t.downloadStopped}
            {:else if fetch && (fetch.downloaded || fetch.refused)}
              {t.lastDownload(summary)}
            {/if}
            {fetch?.nextAt ? t.nextDownload(when(lang, fetch.nextAt)) : t.downloadsManual}
          </p>
          <button class="button quiet" onclick={() => ipc.act({ action: "download_now" })}>{t.downloadNow}</button>
        {/if}
      </div>

      {#if view.suggestion}
        {@const s = view.suggestion}
        <div class="note">
          <span>{t.suggestion(s.bans, s.name)}</span>
          <span class="pair">
            <button class="button" onclick={() => ipc.blockTag(s.tagId, s.name)}>{t.blockTag}</button>
            <button class="button quiet" onclick={() => ipc.dismissSuggestion(s.tagId)}>{t.dismiss}</button>
          </span>
        </div>
      {/if}
    </div>
  {/if}
</section>

<style>
  .now {
    max-width: 1240px;
    margin: 0 auto;
    padding: 34px 40px 40px;
  }

  .desk {
    position: relative;
    margin: 0 auto;
  }

  .screen {
    position: absolute;
    margin: 0;
    overflow: hidden;
    border-radius: 4px;
    background: var(--raised);
    box-shadow:
      0 0 0 1px var(--line),
      0 18px 40px -22px rgb(0 0 0 / 0.7);
    display: grid;
    place-items: center;
  }
  :global(:root.light) .screen {
    box-shadow:
      0 0 0 1px var(--line),
      0 14px 30px -20px rgb(0 0 0 / 0.35);
  }
  .screen img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .nothing {
    padding: 12px;
    text-align: center;
  }
  .busy {
    position: absolute;
    inset: auto 0 0 0;
    height: 2px;
    background: var(--accent);
    animation: busy 1.2s ease-in-out infinite;
    transform-origin: left;
  }
  @keyframes busy {
    0% {
      transform: scaleX(0);
    }
    60% {
      transform: scaleX(1);
      opacity: 1;
    }
    100% {
      transform: scaleX(1);
      opacity: 0;
    }
  }

  .labels {
    position: relative;
    margin: 18px auto 0;
    min-height: 150px;
  }
  .label {
    position: absolute;
    top: 0;
  }
  .labels.stacked {
    display: flex;
    gap: 32px;
  }
  .labels.stacked .label {
    position: static;
    flex: 1;
  }
  .which {
    font-size: 12px;
    margin-bottom: 2px;
  }
  .title {
    font-size: 28px;
    margin-bottom: 6px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 12px;
  }
  .heart {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.4;
  }
  .heart.on {
    fill: var(--accent);
    stroke: var(--accent);
  }

  .status {
    margin: 30px auto 0;
    max-width: 760px;
    display: grid;
    gap: 14px;
  }

  .rhythm {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 18px;
  }
  .clock p {
    text-align: center;
    font-size: 15px;
    margin-bottom: 8px;
  }
  .bar {
    height: 2px;
    background: var(--line);
    border-radius: 2px;
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transform-origin: left;
    transition: transform 250ms linear;
  }

  .downloads,
  .note {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .note {
    padding: 10px 14px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--raised);
  }
  .pair {
    display: flex;
    gap: 8px;
  }

  .empty {
    max-width: 460px;
    margin: 12vh auto 0;
    display: grid;
    gap: 12px;
    justify-items: start;
  }
  .empty h1 {
    font-size: 28px;
  }
</style>
