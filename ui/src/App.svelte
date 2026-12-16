<!--
  The window: three places named by words at the top (Now, Collection, Settings), or the first
  run for a new user. Its colours come from the picture on the main screen (Chameleon) and slide
  to the next one's when the wallpaper changes.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { app, go, type Page } from "./lib/app.svelte";
  import { cssVariables, tokens, type Mode } from "./lib/chameleon";
  import { i18n } from "./lib/i18n/index.svelte";
  import { ipc } from "./lib/ipc";
  import Now from "./screens/Now.svelte";
  import Collection from "./screens/Collection.svelte";
  import Settings from "./screens/Settings.svelte";
  import FirstRun from "./screens/FirstRun.svelte";

  const t = $derived(i18n.t);

  const forced = new URLSearchParams(location.search).get("scheme");
  const dark = matchMedia("(prefers-color-scheme: dark)");
  let systemMode = $state<Mode>(dark.matches ? "dark" : "light");
  const mode = $derived<Mode>(forced === "light" || forced === "dark" ? forced : systemMode);

  /** The main screen's picture gives the colours. */
  const swatch = $derived(app.view?.screens.find((s) => s.picture)?.picture?.swatch ?? null);

  $effect(() => {
    const root = document.documentElement;
    for (const [name, value] of Object.entries(cssVariables(tokens(swatch, mode)))) {
      root.style.setProperty(name, value);
    }
    root.classList.toggle("light", mode === "light");
  });

  onMount(() => {
    const onScheme = () => (systemMode = dark.matches ? "dark" : "light");
    dark.addEventListener("change", onScheme);
    let unlisten: (() => void) | undefined;
    let unlistenUpdate: (() => void) | undefined;
    (async () => {
      const [info, view] = await Promise.all([ipc.appInfo(), ipc.view()]);
      i18n.lang = info.lang;
      app.info = info;
      app.view = view;
      unlisten = await ipc.onView((v) => (app.view = v));
      app.update = await ipc.update();
      unlistenUpdate = await ipc.onUpdate((u) => (app.update = u));
    })().catch((e) => console.error(e));
    return () => {
      dark.removeEventListener("change", onScheme);
      unlisten?.();
      unlistenUpdate?.();
    };
  });

  const places: { page: Page; label: () => string }[] = [
    { page: "now", label: () => t.now },
    { page: "collection", label: () => t.collection },
    { page: "settings", label: () => t.settings },
  ];

  const paused = $derived(app.view?.paused ?? false);
</script>

{#if app.info?.setupPending}
  <FirstRun />
{:else if app.info}
  <div class="window">
    <header>
      <nav aria-label="Kabegami">
        {#each places as place (place.page)}
          <button
            class="place"
            class:current={app.page === place.page}
            aria-current={app.page === place.page ? "page" : undefined}
            onclick={() => go(place.page)}>{place.label()}</button
          >
        {/each}
      </nav>
      <div class="side">
        {#if app.update && app.page !== "settings"}
          <button class="button" onclick={() => go("settings")}>{t.updateReady(app.update.version)}</button>
        {/if}
        {#if app.page === "now" && app.view && !app.view.empty}
          <button class="button quiet" onclick={() => ipc.act({ action: "pause" })}>
            {paused ? t.resume : t.pause}
          </button>
        {/if}
      </div>
    </header>
    <main>
      {#if app.page === "now"}
        <Now />
      {:else if app.page === "collection"}
        <Collection />
      {:else}
        <Settings />
      {/if}
    </main>
  </div>
{/if}

<style>
  .window {
    display: grid;
    grid-template-rows: auto 1fr;
    height: 100%;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 10px 28px 0;
    border-bottom: 1px solid var(--line);
  }

  .side {
    display: flex;
    gap: 10px;
  }

  nav {
    display: flex;
    gap: 26px;
  }

  .place {
    position: relative;
    padding: 8px 0 11px;
    border: 0;
    background: none;
    color: var(--ink-soft);
    font: 500 15px/1.2 var(--display);
  }
  .place:hover {
    color: var(--ink);
  }
  .place.current {
    color: var(--ink);
  }
  .place.current::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 2px;
    border-radius: 2px 2px 0 0;
    background: var(--accent);
  }

  main {
    min-height: 0;
    overflow: auto;
  }
</style>
