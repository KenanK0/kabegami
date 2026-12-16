<!--
  The palette: the wallpaper's museum label. The desktop is the painting; this card sits under
  it with the title of the work in italics, its medium and size, and the keys to act on it.
  The card is dyed in the wallpaper's own colours ("Chameleon"); everything else stays quiet.
-->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { commandKey, undoKeys } from "../lib/platform";
  import type { Action, Info, PaletteView } from "./types";
  import { date, size, t, website } from "./i18n";

  let view = $state<PaletteView | null>(null);
  /** The screen the palette acts on: the one under the mouse when it opened. */
  let here = $state<string | null>(null);
  let mode = $state<"main" | "reasons" | "info">("main");
  let info = $state<Info | null>(null);
  let infoFor = $state<string | null>(null);
  let infoLoading = $state(false);
  let notice = $state<string | null>(null);
  let now = $state(Date.now());
  /** Bumped at each opening, to replay the entrance. */
  let opened = $state(0);
  /** Hidden (or about to be): the card shows nothing stale when the window comes back. */
  let asleep = $state(true);
  let shell = $state<HTMLElement>();

  const screens = $derived(view?.screens ?? []);
  const current = $derived(screens.find((s) => s.id === here) ?? screens[0] ?? null);
  const picture = $derived(current?.picture ?? null);
  const swatch = $derived(picture?.swatch ?? null);
  /** The ban the user just undid: its bar goes at once, while the engine may still be busy. */
  let undone = $state<string | null>(null);
  const pending = $derived(
    view?.pendingBan && view.pendingBan.id !== undone ? view.pendingBan : null,
  );
  const secondsLeft = $derived(pending ? Math.max(0, Math.ceil((pending.endsAt - now) / 1000)) : 0);
  const pendingShare = $derived(
    pending ? Math.min(1, Math.max(0, (pending.endsAt - now) / (pending.seconds * 1000))) : 0,
  );

  /** The screens as a tiny map, so it is clear which one the palette acts on. */
  const map = $derived.by(() => {
    if (screens.length < 2) return null;
    const left = Math.min(...screens.map((s) => s.x));
    const top = Math.min(...screens.map((s) => s.y));
    const right = Math.max(...screens.map((s) => s.x + s.width));
    const bottom = Math.max(...screens.map((s) => s.y + s.height));
    const scale = Math.min(58 / (right - left), 26 / (bottom - top));
    return {
      width: Math.round((right - left) * scale),
      height: Math.round((bottom - top) * scale),
      rects: screens.map((s, i) => ({
        id: s.id,
        n: i + 1,
        x: Math.round((s.x - left) * scale),
        y: Math.round((s.y - top) * scale),
        w: Math.round(s.width * scale),
        h: Math.round(s.height * scale),
      })),
    };
  });

  function fit() {
    if (!shell) return;
    const box = shell.getBoundingClientRect();
    invoke("palette_fit", { width: Math.ceil(box.width), height: Math.ceil(box.height) });
  }

  function act(action: Action) {
    invoke("palette_act", { action }).catch((e) => console.error(e));
  }

  function hide() {
    mode = "main";
    invoke("palette_hide");
  }

  function ban(reason: number) {
    if (!current?.picture) return;
    act({ action: "ban", screen: current.id, reason: t.reasonKeys[reason] });
    mode = "main";
  }

  function undo() {
    if (!pending) return;
    undone = pending.id;
    act({ action: "undo" });
  }

  function switchScreen(step: number) {
    const index = screens.findIndex((s) => s.id === current?.id);
    here = screens[(index + step + screens.length) % screens.length].id;
  }

  function block() {
    const s = view?.suggestion;
    if (!s) return;
    act({ action: "block_tag", tag_id: s.tagId, name: s.name });
    notice = t.blocked(s.name);
    setTimeout(() => (notice = null), 5000);
  }

  async function loadInfo(id: string) {
    infoFor = id;
    infoLoading = true;
    info = null;
    try {
      info = await invoke<Info>("palette_info", { id });
    } catch (e) {
      console.error(e);
    } finally {
      infoLoading = false;
    }
  }

  // The card follows the wallpaper shown, even when it changes while open.
  $effect(() => {
    if (mode === "info" && picture && infoFor !== picture.id) loadInfo(picture.id);
  });

  // The undo countdown ticks only while a ban is pending.
  $effect(() => {
    if (!pending) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 200);
    return () => clearInterval(timer);
  });

  function onkeydown(e: KeyboardEvent) {
    if (commandKey(e) && e.key.toLowerCase() === "z") {
      undo();
      e.preventDefault();
      return;
    }
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    // A focused button handles its own Enter and Space.
    if ((e.key === "Enter" || e.key === " ") && e.target instanceof HTMLButtonElement) return;
    if (mode === "reasons") {
      const n = Number(e.key);
      if (n >= 1 && n <= t.reasons.length) ban(n - 1);
      else if (e.key === "Escape") mode = "main";
      else return;
      e.preventDefault();
      return;
    }
    switch (e.key) {
      case "ArrowRight":
        act({ action: "next" });
        break;
      case "ArrowLeft":
        act({ action: "previous" });
        break;
      case "f":
      case "F":
        if (current?.picture) act({ action: "favourite", screen: current.id });
        break;
      case "b":
      case "B":
        if (current?.picture) mode = "reasons";
        break;
      case "i":
      case "I":
        mode = mode === "info" ? "main" : "info";
        break;
      case "Enter":
        if (mode === "info" && picture) act({ action: "open_page", id: picture.id });
        break;
      case "Tab":
        if (screens.length < 2) return;
        switchScreen(e.shiftKey ? -1 : 1);
        break;
      case "Escape":
        if (mode !== "main") mode = "main";
        else hide();
        break;
      default:
        return;
    }
    e.preventDefault();
  }

  onMount(() => {
    invoke<PaletteView>("palette_view").then((v) => (view = v));
    const unlisten = [
      listen<PaletteView>("palette:view", (e) => (view = e.payload)),
      listen<{ here: string | null; view: PaletteView }>("palette:open", async (e) => {
        here = e.payload.here;
        view = e.payload.view;
        mode = "main";
        info = null;
        infoFor = null;
        asleep = false;
        opened += 1;
        await tick();
        shell?.focus();
        fit();
      }),
    ];
    const sleep = () => (asleep = true);
    window.addEventListener("blur", sleep);
    // Listening now: the hidden page may rest until it opens.
    Promise.all(unlisten).then(() => invoke("palette_ready"));
    // The window takes the size of the card, anchored to the bottom of the screen.
    const resized = new ResizeObserver(fit);
    if (shell) resized.observe(shell);
    return () => {
      window.removeEventListener("blur", sleep);
      resized.disconnect();
      unlisten.forEach((p) => p.then((stop) => stop()));
    };
  });
</script>

<svelte:window {onkeydown} />

<div class="shell" class:asleep bind:this={shell} tabindex="-1">
  {#key opened}
    <section
      class="card"
      class:light={swatch?.light}
      style:--dominant={swatch?.dominant ?? "#3d4452"}
      style:--vivid={swatch?.vivid ?? "#a3b4cc"}
      aria-busy={view?.busy ?? false}
    >
      {#if view?.busy}<div class="busy" aria-hidden="true"></div>{/if}

      {#if view?.suggestion && !pending}
        <div class="banner">
          <p>{t.suggestion(view.suggestion.bans, view.suggestion.name)}</p>
          <div class="choices">
            <button class="action" onclick={block}>{t.blockTag}</button>
            <button
              class="quiet"
              onclick={() => view?.suggestion && act({ action: "dismiss_suggestion", tag_id: view.suggestion.tagId })}
              >{t.dismiss}</button
            >
          </div>
        </div>
      {/if}
      {#if notice}<p class="notice" role="status">{notice}</p>{/if}

      {#if view?.empty}
        <div class="empty">
          <p class="title">{t.empty}</p>
          <p class="line">{t.emptyHint}</p>
          <button class="action" onclick={() => act({ action: "download_now" })}>{t.downloadNow}</button>
        </div>
      {:else}
        <div class="label" class:mapped={map}>
          <figure class="art">
            {#if picture?.thumb}
              <img src={picture.thumb} alt={picture.work} />
            {:else}
              <div class="blank"></div>
            {/if}
          </figure>

          <div class="cartel">
            {#if picture}
              <h1 class="title">{picture.work}</h1>
              {#if mode === "info"}
                <p class="line">{picture.file ?? t.wallhaven(picture.id)}</p>
                <p class="line">
                  {info ? t.image(info.format) : ""}{info && picture.width ? ", " : ""}{size(picture.width, picture.height)}
                </p>
                <p class="line">{t.added(date(picture.addedAt))}</p>
                {#if picture.favourite}<p class="line favourite">{t.isFavourite}</p>{/if}
                {#if info?.uploader}<p class="line">{t.uploadedBy(info.uploader)}</p>{/if}
                {#if info?.source}
                  {@const site = website(info.source)}
                  {#if site}
                    <button class="link" onclick={() => act({ action: "open_source", id: picture.id })}>{t.source(site)}</button>
                  {:else}
                    <p class="line">{t.source(info.source)}</p>
                  {/if}
                {/if}
                <p class="tags">
                  {#if picture.file}
                    <!-- The user's own: no tags. -->
                  {:else if infoLoading}
                    {t.tagsLoading}
                  {:else if info?.tags?.length}
                    {t.tags} : {info.tags.join(", ")}
                  {:else if info}
                    {t.tagsOffline}
                  {/if}
                </p>
                <button class="link" onclick={() => act({ action: "open_page", id: picture.id })}>
                  {picture.file ? t.openFile : t.openWallhaven}<kbd>{t.enterKey}</kbd>
                </button>
              {:else}
                <p class="line">
                  {picture.file ?? `Wallhaven ${picture.id}`}{picture.width ? `, ${size(picture.width, picture.height)}` : ""}
                </p>
                {#if picture.favourite}<p class="line favourite">{t.isFavourite}</p>{/if}
              {/if}
            {:else}
              <p class="line">{t.noPicture}</p>
            {/if}
            {#if view?.paused}<p class="line">{t.paused}</p>{/if}
          </div>

          {#if map}
            <div class="screens" style:width="{map.width}px" style:height="{map.height}px" role="group" aria-label={t.switchScreen}>
              {#each map.rects as r (r.id)}
                <button
                  class="screen"
                  class:here={r.id === current?.id}
                  style:left="{r.x}px"
                  style:top="{r.y}px"
                  style:width="{r.w}px"
                  style:height="{r.h}px"
                  aria-label={t.screen(r.n, map.rects.length)}
                  aria-pressed={r.id === current?.id}
                  onclick={() => (here = r.id)}
                ></button>
              {/each}
            </div>
          {/if}
        </div>
      {/if}

      {#if pending}
        <div class="undo" role="status">
          <p>{t.banned(secondsLeft)}</p>
          <button class="action" onclick={undo}>{t.undo}<kbd>{undoKeys.join(" ")}</kbd></button>
          <div class="countdown" style:--share={pendingShare} aria-hidden="true"></div>
        </div>
      {/if}

      {#if !view?.empty}
        <footer class="keys">
          {#if mode === "reasons"}
            <p class="ask">{t.whyBan}</p>
            {#each t.reasons as reason, i (reason)}
              <button class="key" onclick={() => ban(i)}><kbd>{i + 1}</kbd>{reason}</button>
            {/each}
            <span class="gap"></span>
            <button class="key" onclick={() => (mode = "main")}><kbd>{t.escKey}</kbd>{t.back}</button>
          {:else}
            <button class="key" onclick={() => act({ action: "previous" })}><kbd>←</kbd>{t.previous}</button>
            <button class="key" onclick={() => act({ action: "next" })}><kbd>→</kbd>{t.next}</button>
            <span class="gap"></span>
            <button
              class="key"
              aria-pressed={picture?.favourite ?? false}
              disabled={!picture}
              onclick={() => current && act({ action: "favourite", screen: current.id })}
              ><kbd>F</kbd>{t.favourite}</button
            >
            <button class="key" disabled={!picture} onclick={() => (mode = "reasons")}><kbd>B</kbd>{t.ban}</button>
            <button class="key" aria-pressed={mode === "info"} disabled={!picture} onclick={() => (mode = mode === "info" ? "main" : "info")}
              ><kbd>I</kbd>{t.info}</button
            >
          {/if}
        </footer>
      {/if}
    </section>
  {/key}
</div>

<style>
  :global(html),
  :global(body) {
    margin: 0;
    background: transparent;
    overflow: hidden;
  }

  /* Room around the card for its whole shadow: the window is exactly this size, and cuts the rest. */
  .shell {
    display: inline-block;
    padding: 16px 30px 52px;
    outline: none;
  }
  .shell.asleep {
    visibility: hidden;
  }

  .card {
    /* The two colours of the wallpaper, and everything derived from them. */
    --dominant: #3d4452;
    --vivid: #a3b4cc;
    --mix: color-mix(in oklab, var(--dominant) 78%, var(--vivid));
    --ground: oklch(from var(--mix) 0.25 min(c, 0.06) h);
    --ink: oklch(from var(--mix) 0.96 min(c, 0.014) h);
    --ink-soft: oklch(from var(--mix) 0.8 min(c, 0.03) h);
    --line: oklch(from var(--mix) 0.37 min(c, 0.05) h);
    --accent: oklch(from var(--vivid) 0.83 clamp(0.05, c, 0.15) h);
    --on-accent: oklch(from var(--vivid) 0.22 min(c, 0.04) h);
    --wash: oklch(from var(--vivid) 0.83 clamp(0.05, c, 0.15) h / 0.13);

    position: relative;
    box-sizing: border-box;
    width: 560px;
    overflow: hidden;
    border-radius: 14px;
    background: var(--ground);
    color: var(--ink);
    box-shadow:
      0 0 0 1px var(--line),
      0 22px 46px -16px oklch(from var(--ground) 0.06 c h / 0.8),
      0 4px 12px -6px oklch(0 0 0 / 0.45);
    font:
      13px/1.42 "Segoe UI Variable Text",
      "Segoe UI",
      system-ui,
      sans-serif;
    transition:
      background-color 500ms ease,
      color 500ms ease,
      box-shadow 500ms ease;
    animation: rise 170ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }

  .card.light {
    --ground: oklch(from var(--mix) 0.955 min(c, 0.025) h);
    --ink: oklch(from var(--mix) 0.22 min(c, 0.03) h);
    --ink-soft: oklch(from var(--mix) 0.43 min(c, 0.04) h);
    --line: oklch(from var(--mix) 0.85 min(c, 0.04) h);
    --accent: oklch(from var(--vivid) 0.48 clamp(0.08, c, 0.17) h);
    --on-accent: oklch(from var(--vivid) 0.98 0.01 h);
    --wash: oklch(from var(--vivid) 0.48 clamp(0.08, c, 0.17) h / 0.1);
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(6px) scale(0.985);
    }
  }

  /* A change is under way: a thread of the accent runs along the top edge. */
  .busy {
    position: absolute;
    inset: 0 0 auto;
    height: 2px;
    overflow: hidden;
  }
  .busy::after {
    content: "";
    position: absolute;
    inset: 0 auto 0 0;
    width: 36%;
    background: var(--accent);
    animation: thread 1.1s ease-in-out infinite;
  }
  @keyframes thread {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(280%);
    }
  }

  /* The label: the picture, then its cartel. */
  .label {
    display: grid;
    grid-template-columns: 168px 1fr;
    gap: 18px;
    padding: 18px 18px 16px;
    position: relative;
  }
  .label.mapped .cartel {
    padding-right: 72px;
  }

  .art {
    margin: 0;
  }
  .art img,
  .blank {
    display: block;
    width: 168px;
    aspect-ratio: 16 / 9;
    object-fit: cover;
    border-radius: 7px;
    background: var(--line);
  }

  .cartel {
    min-width: 0;
  }

  .title {
    margin: 0 0 7px;
    font-family: "Newsreader Variable", Georgia, serif;
    font-style: italic;
    font-weight: 500;
    font-optical-sizing: auto;
    font-size: 24px;
    line-height: 1.1;
    letter-spacing: -0.01em;
    text-wrap: balance;
  }

  .line {
    margin: 0;
    color: var(--ink-soft);
  }
  .line.favourite {
    color: var(--accent);
  }
  .line.favourite::before {
    content: "♥\00a0";
  }

  .tags {
    margin: 8px 0 10px;
    color: var(--ink-soft);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .screens {
    position: absolute;
    top: 18px;
    right: 18px;
  }
  .screen {
    position: absolute;
    box-sizing: border-box;
    margin: 0;
    padding: 0;
    border: 1.5px solid var(--ink-soft);
    border-radius: 2px;
    background: transparent;
    transform: scale(0.92);
  }
  .screen.here {
    background: var(--accent);
    border-color: var(--accent);
  }

  /* The keys, like the caption strip under a label. */
  .keys {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 10px;
    padding: 9px 12px 10px;
    border-top: 1px solid var(--line);
  }
  .gap {
    flex: 1;
  }
  .ask {
    margin: 0 6px 0 4px;
    color: var(--ink);
    font-weight: 600;
  }

  button {
    font: inherit;
    color: inherit;
  }

  .key {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 4px 6px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--ink-soft);
  }
  .key:hover:not(:disabled) {
    color: var(--ink);
    background: var(--wash);
  }
  .key:disabled {
    opacity: 0.45;
  }

  kbd {
    box-sizing: border-box;
    display: inline-grid;
    place-items: center;
    min-width: 21px;
    height: 21px;
    padding: 0 5px;
    border: 1px solid var(--line);
    border-bottom-width: 2px;
    border-radius: 5px;
    color: var(--ink);
    font: 600 11px/1 "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif;
    white-space: nowrap;
  }
  .key[aria-pressed="true"] kbd {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }

  .action {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 5px 10px;
    border: 0;
    border-radius: 7px;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .action kbd {
    border-color: color-mix(in oklab, var(--on-accent) 35%, transparent);
    color: var(--on-accent);
  }
  .quiet {
    padding: 5px 8px;
    border: 0;
    border-radius: 7px;
    background: none;
    color: var(--ink-soft);
  }
  .quiet:hover {
    color: var(--ink);
  }

  .link {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 3px;
    text-decoration-thickness: 1px;
  }

  :where(button):focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .banner {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 11px 14px 11px 18px;
    background: var(--wash);
    border-bottom: 1px solid var(--line);
  }
  .banner p {
    flex: 1;
    margin: 0;
  }
  .choices {
    display: flex;
    gap: 2px;
  }

  .notice {
    margin: 0;
    padding: 10px 18px;
    color: var(--accent);
    border-bottom: 1px solid var(--line);
  }

  .undo {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 14px 12px 18px;
    background: var(--wash);
    border-top: 1px solid var(--line);
  }
  .undo p {
    flex: 1;
    margin: 0;
    font-variant-numeric: tabular-nums;
  }
  .countdown {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 2px;
    width: calc(var(--share) * 100%);
    background: var(--accent);
    transition: width 200ms linear;
  }

  .empty {
    padding: 20px 22px;
  }
  .empty .line {
    margin-bottom: 12px;
  }

  @media (prefers-reduced-motion: reduce) {
    .card {
      animation: none;
      transition: none;
    }
    .busy::after {
      animation: none;
      width: 100%;
      opacity: 0.5;
    }
    .countdown {
      transition: none;
    }
  }
</style>
