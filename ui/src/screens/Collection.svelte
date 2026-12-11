<!--
  Collection: the reserve of the museum. On the left, Favourites, History, Banned, then the
  works; on the right, what is chosen. Adding or editing a work happens on the right too.
-->
<script lang="ts">
  import { app } from "../lib/app.svelte";
  import { i18n } from "../lib/i18n/index.svelte";
  import { banReason, isLocal, longDate, shortTime, wallhavenThumb } from "../lib/i18n/format";
  import { ipc, thumbUrl } from "../lib/ipc";
  import type { BanRecord, CollectionSummary, PictureItem, RoundView, WorkEntry } from "../lib/types";
  import PictureGrid from "../components/PictureGrid.svelte";
  import WorkEditor from "./WorkEditor.svelte";

  const t = $derived(i18n.t);
  const lang = $derived(i18n.lang);
  const revision = $derived(app.view?.revision ?? 0);

  let summary = $state<CollectionSummary | null>(null);
  let pictures = $state<PictureItem[] | null>(null);
  let rounds = $state<RoundView[] | null>(null);
  let bans = $state<BanRecord[] | null>(null);
  let moreHistory = $state(true);
  let removeDialog = $state<HTMLDialogElement>();

  const followed = $derived(summary?.works.filter((w) => w.kind) ?? []);
  const folders = $derived(summary?.works.filter((w) => w.local) ?? []);
  const orphans = $derived(summary?.works.filter((w) => !w.kind && !w.local) ?? []);
  const shelf = $derived(app.shelf);
  const work = $derived(
    shelf.kind === "work" ? (summary?.works.find((w) => w.name === shelf.name) ?? null) : null,
  );

  $effect(() => {
    void revision;
    ipc.summary().then((s) => (summary = s));
  });

  $effect(() => {
    void revision;
    const s = shelf;
    if (s.kind === "work" || s.kind === "favourites") {
      ipc.pictures(s.kind === "work" ? s.name : null, s.kind === "favourites").then((p) => (pictures = p));
    } else if (s.kind === "history") {
      ipc.history(null).then((r) => {
        rounds = r;
        moreHistory = r.length > 0;
      });
    } else if (s.kind === "banned") {
      ipc.bans().then((b) => (bans = b));
    }
  });

  async function earlier() {
    const last = rounds?.at(-1);
    if (!last) return;
    const older = await ipc.history(last.round);
    rounds = [...(rounds ?? []), ...older];
    moreHistory = older.length > 0;
  }

  function remove(keepFiles: boolean) {
    if (!work) return;
    ipc.act({ action: "remove_work", name: work.name, keep_files: keepFiles });
    removeDialog?.close();
    app.shelf = { kind: "favourites" };
  }

  function select(name: string) {
    app.shelf = { kind: "work", name };
  }

  function workLine(w: WorkEntry) {
    if (w.local) return t.ownFolderLine(w.wallpapers);
    if (!w.kind) return t.notFollowedLine(w.wallpapers);
    if (w.kind === "discovery") return t.discoveryLine(w.wallpapers);
    return t.workLine(w.wallpapers, w.cap, w.perRun);
  }
</script>

{#snippet others(entries: WorkEntry[])}
  <ul class="list works">
    {#each entries as w (w.name)}
      <li>
        <button class:current={shelf.kind === "work" && shelf.name === w.name} onclick={() => select(w.name)}>
          <span class="work-name">{w.name}</span><span class="count">{w.wallpapers}</span>
        </button>
      </li>
    {/each}
  </ul>
{/snippet}

<div class="collection">
  <aside>
    <ul class="list">
      <li>
        <button class:current={shelf.kind === "favourites"} onclick={() => (app.shelf = { kind: "favourites" })}>
          <span>{t.favourites}</span><span class="count">{summary?.favourites ?? ""}</span>
        </button>
      </li>
      <li>
        <button class:current={shelf.kind === "history"} onclick={() => (app.shelf = { kind: "history" })}>
          <span>{t.history}</span>
        </button>
      </li>
      <li>
        <button class:current={shelf.kind === "banned"} onclick={() => (app.shelf = { kind: "banned" })}>
          <span>{t.bannedList}</span><span class="count">{summary?.banned || ""}</span>
        </button>
      </li>
    </ul>
    <ul class="list works">
      {#each followed as w (w.name)}
        <li>
          <button
            class:current={(shelf.kind === "work" || shelf.kind === "edit") && shelf.name === w.name}
            onclick={() => select(w.name)}
          >
            <span class="work-name">{w.name}</span><span class="count">{w.wallpapers}</span>
          </button>
        </li>
      {/each}
    </ul>
    {#if folders.length}
      <p class="group soft">{t.ownFolders}</p>
      {@render others(folders)}
    {/if}
    {#if orphans.length}
      <p class="group soft">{t.notFollowed}</p>
      {@render others(orphans)}
    {/if}
    <button class="add" class:current={shelf.kind === "add"} onclick={() => (app.shelf = { kind: "add" })}>
      + {t.addWork}
    </button>
  </aside>

  <section class="shelf">
    {#if shelf.kind === "add"}
      <WorkEditor query={shelf.query ?? ""} />
    {:else if shelf.kind === "edit"}
      {#key shelf.name}
        <WorkEditor editing={shelf.name} />
      {/key}
    {:else if shelf.kind === "work"}
      {#if work}
        <header class="head">
          <div>
            <h1 class="work-name big">{work.name}</h1>
            <p class="soft">{workLine(work)}</p>
            {#if work.kind && work.kind !== "discovery"}
              <p class="soft">
                {t.kindLabel[work.kind]}.
                {t.tagsLabel}{t.colon}
                {#each work.tags as tag, i (tag)}{#if i},
                  {/if}<a href="https://wallhaven.cc/tag/{tag}" target="_blank" rel="noreferrer">{tag}</a>{/each}
              </p>
            {/if}
          </div>
          {#if work.kind}
            <div class="pair">
              {#if work.kind !== "discovery"}
                <button class="button" onclick={() => (app.shelf = { kind: "edit", name: work.name })}>{t.edit}</button>
              {/if}
              <button class="button quiet" onclick={() => removeDialog?.showModal()}>{t.remove}</button>
            </div>
          {/if}
        </header>
        {#if pictures?.length}
          <PictureGrid {pictures} />
        {:else if pictures}
          <p class="soft">{t.workEmpty(work.perRun)}</p>
        {/if}
      {/if}
    {:else if shelf.kind === "favourites"}
      <header class="head">
        <div>
          <h1 class="big">{t.favourites}</h1>
          <p class="soft">{t.favouritesLine(summary?.favourites ?? 0)}</p>
        </div>
      </header>
      {#if pictures?.length}
        <PictureGrid {pictures} showWork />
      {:else if pictures}
        <p class="soft">{t.favouritesEmpty}</p>
      {/if}
    {:else if shelf.kind === "history"}
      <header class="head">
        <div>
          <h1 class="big">{t.history}</h1>
          <p class="soft">{t.historyLine}</p>
        </div>
      </header>
      {#if rounds?.length}
        <ol class="log">
          {#each rounds as r (r.round)}
            <li>
              <time class="soft" datetime={r.shownAt}>{shortTime(lang, r.shownAt)}</time>
              <div class="picks">
                {#each r.picks as pick (pick.screen)}
                  <div class="pick">
                    {#if pick.work}
                      <img src={thumbUrl(pick.id)} alt="" loading="lazy" />
                      <span class="work-name">{pick.work}</span>
                    {:else}
                      <span class="gone"></span>
                      <span class="soft">{t.gone}</span>
                    {/if}
                  </div>
                {/each}
              </div>
            </li>
          {/each}
        </ol>
        {#if moreHistory}
          <button class="button quiet more" onclick={earlier}>{t.earlier}</button>
        {/if}
      {:else if rounds}
        <p class="soft">{t.historyEmpty}</p>
      {/if}
    {:else if shelf.kind === "banned"}
      <header class="head">
        <div>
          <h1 class="big">{t.bannedList}</h1>
          <p class="soft">{t.bannedLine(bans?.length ?? 0)}</p>
        </div>
      </header>
      {#if bans?.length}
        <ul class="bans">
          {#each bans as b (b.id)}
            <li>
              {#if isLocal(b.id)}
                <span class="gone"></span>
              {:else}
                <img src={wallhavenThumb(b.id)} alt="" loading="lazy" />
              {/if}
              <div>
                {#if b.work}<p class="work-name">{b.work}</p>{/if}
                <p>{banReason(t, b.why)}</p>
                <p class="soft">{t.bannedOn(longDate(lang, b.at))}{b.tags.length ? ". " + b.tags.slice(0, 6).join(", ") : ""}</p>
              </div>
              <button class="button" onclick={() => ipc.act({ action: "unban", id: b.id })}>{t.allowAgain}</button>
            </li>
          {/each}
        </ul>
      {:else if bans}
        <p class="soft">{t.bannedEmpty}</p>
      {/if}
    {/if}
  </section>
</div>

<dialog bind:this={removeDialog} aria-labelledby="remove-title">
  {#if work}
    <h2 id="remove-title">{t.removeTitle(work.name)}</h2>
    <div class="choices">
      <button class="button" onclick={() => remove(false)}>{t.removeDelete(work.wallpapers - work.favourites)}</button>
      <button class="button" onclick={() => remove(true)}>{t.removeKeep}</button>
      <button class="button quiet" onclick={() => removeDialog?.close()}>{t.cancel}</button>
    </div>
  {/if}
</dialog>

<style>
  .collection {
    display: grid;
    grid-template-columns: 248px 1fr;
    height: 100%;
  }

  aside {
    border-right: 1px solid var(--line);
    padding: 18px 10px 24px 18px;
    overflow: auto;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .list button,
  .add {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 10px;
    width: 100%;
    padding: 5px 10px;
    border: 0;
    border-radius: 5px;
    background: none;
    color: var(--ink);
    text-align: left;
  }
  .list button:hover,
  .add:hover {
    background: var(--raised);
  }
  .list button.current,
  .add.current {
    background: var(--raised);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .works {
    margin-top: 10px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }
  .works .work-name {
    font-size: 15px;
  }
  .count {
    color: var(--ink-soft);
    font-size: 12px;
  }
  .group {
    margin: 14px 10px 0;
    font-size: 12px;
  }
  .add {
    margin-top: 12px;
    color: var(--accent);
  }

  .shelf {
    padding: 26px 32px 40px;
    overflow: auto;
    min-width: 0;
  }
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 20px;
    margin-bottom: 20px;
  }
  .head p {
    max-width: 68ch;
  }
  .big {
    font-size: 28px;
    margin-bottom: 4px;
  }
  h1.big:not(.work-name) {
    font-weight: 600;
  }
  .pair {
    display: flex;
    gap: 8px;
  }

  .log {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .log li {
    display: grid;
    grid-template-columns: 110px 1fr;
    gap: 16px;
    align-items: center;
    padding: 8px 0;
    border-top: 1px solid var(--line);
  }
  .picks {
    display: flex;
    gap: 18px;
    flex-wrap: wrap;
  }
  .pick {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .pick img,
  .gone {
    width: 96px;
    aspect-ratio: 16 / 9;
    object-fit: cover;
    border-radius: 3px;
    background: var(--raised);
  }
  .pick .work-name {
    font-size: 15px;
  }
  .more {
    margin-top: 10px;
  }

  .bans {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .bans li {
    display: grid;
    grid-template-columns: 160px 1fr auto;
    gap: 18px;
    align-items: center;
    padding: 12px 0;
    border-top: 1px solid var(--line);
  }
  .bans img {
    width: 160px;
    aspect-ratio: 16 / 9;
    object-fit: cover;
    border-radius: 4px;
    background: var(--raised);
  }
  .bans .work-name {
    font-size: 20px;
    margin-bottom: 2px;
  }

  .choices {
    display: grid;
    gap: 8px;
    margin-top: 16px;
  }
  dialog h2 {
    font-size: 15px;
  }
</style>
