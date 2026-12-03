<!--
  Adding (or editing) a work: type its name, pick the right Wallhaven tags among the ones found,
  say what it is, and see what the next download would bring and what it would refuse, and why.
-->
<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { app } from "../lib/app.svelte";
  import { i18n } from "../lib/i18n/index.svelte";
  import { reason, size } from "../lib/i18n/format";
  import { ipc, problemsOf } from "../lib/ipc";
  import type { Kind, PreviewItem, Problem, Settings, TagHit, Work } from "../lib/types";

  let { query = "", editing = null }: { query?: string; editing?: string | null } = $props();
  const t = $derived(i18n.t);
  const lang = $derived(i18n.lang);

  let settings = $state<Settings | null>(null);
  // The name starts as the query the editor was opened with.
  // svelte-ignore state_referenced_locally
  let name = $state(query);
  let kind = $state<Kind>("anime");
  let perRun = $state(5);
  let cap = $state(30);
  /** The chosen tags; `null` when only the id is known (an existing work). */
  let chosen = $state<Map<number, TagHit | null>>(new Map());

  let hits = $state<TagHit[] | null>(null);
  let searchedFor = $state("");
  let searching = $state(false);
  let searchFailed = $state(false);

  let items = $state<PreviewItem[]>([]);
  let previewState = $state<"idle" | "loading" | "done" | "failed">("idle");
  let problems = $state<Problem[]>([]);
  let saving = $state(false);

  const accepted = $derived(items.filter((i) => i.verdict === "accepted").length);
  const here = $derived(items.filter((i) => i.verdict === "inCollection").length);
  /** A work already followed under the name being typed. */
  const existing = $derived(
    editing ? null : (settings?.engine.works.find((w) => w.name.toLowerCase() === name.trim().toLowerCase()) ?? null),
  );
  const kinds: Kind[] = ["anime", "game", "theme"];

  onMount(async () => {
    settings = await ipc.settings();
    perRun = settings.engine.defaults.per_run;
    cap = settings.engine.defaults.cap;
    if (editing) {
      const work = settings.engine.works.find((w) => w.name === editing);
      if (work) {
        name = work.name;
        kind = work.kind;
        perRun = work.per_run;
        cap = work.cap;
        chosen = new Map(work.tags.map((id) => [id, null]));
      }
    } else if (query.trim()) {
      void search();
    }
  });

  onDestroy(() => {
    void ipc.stopPreview();
  });

  // Searching while typing, once the user pauses.
  let typing: ReturnType<typeof setTimeout> | undefined;
  function onType() {
    clearTimeout(typing);
    if (editing || name.trim().length < 3) return;
    typing = setTimeout(search, 700);
  }

  async function search() {
    clearTimeout(typing);
    const q = name.trim();
    if (!q || q === searchedFor) return;
    searching = true;
    searchFailed = false;
    try {
      hits = await ipc.tagSearch(q);
      searchedFor = q;
    } catch (e) {
      console.error(e);
      searchFailed = true;
    } finally {
      searching = false;
    }
  }

  function toggle(hit: TagHit) {
    const next = new Map(chosen);
    if (next.has(hit.id)) next.delete(hit.id);
    else next.set(hit.id, hit);
    chosen = next;
  }

  const work = $derived<Work>({
    name: name.trim(),
    kind,
    tags: [...chosen.keys()],
    per_run: perRun,
    cap,
  });

  // The preview follows the chosen tags and the kind, nothing else.
  let waiting: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const tags = [...chosen.keys()];
    const k = kind;
    untrack(() => startPreview({ ...work, kind: k, tags }));
  });

  function startPreview(w: Work) {
    clearTimeout(waiting);
    items = [];
    if (w.tags.length === 0) {
      previewState = "idle";
      void ipc.stopPreview();
      return;
    }
    previewState = "loading";
    waiting = setTimeout(() => {
      ipc
        .preview(w, (e) => {
          if (e.event === "item") {
            const { event: _e, ...item } = e;
            items = [...items, item as PreviewItem];
          } else if (e.event === "done") previewState = "done";
          else previewState = "failed";
        })
        .catch(() => (previewState = "failed"));
    }, 400);
  }

  async function save() {
    if (!settings) return;
    if (work.tags.length === 0) {
      problems = [{ code: "noTags", work: work.name || "?", field: null, message: "" }];
      return;
    }
    saving = true;
    const works = editing
      ? settings.engine.works.map((w) => (w.name === editing ? work : w))
      : [...settings.engine.works, work];
    try {
      await ipc.updateSettings({ engine: { works } });
      app.shelf = { kind: "work", name: work.name };
    } catch (e) {
      problems = problemsOf(e);
    } finally {
      saving = false;
    }
  }

  function problemText(p: Problem): string {
    const m = t.problem;
    switch (p.code) {
      case "emptyName":
        return m.emptyName;
      case "duplicateName":
        return m.duplicateName(p.work ?? "");
      case "noTags":
        return t.noTagChosen;
      case "zero":
        return `${p.field === "cap" ? t.capLabel : t.perRunLabel}${t.colon} ${m.zero()}`;
      case "capBelowPerRun":
        return `${t.capLabel}${t.colon} ${m.capBelowPerRun()}`;
      default:
        return m.other(p.message);
    }
  }

  function verdictText(item: PreviewItem): string {
    switch (item.verdict) {
      case "accepted":
        return "";
      case "inCollection":
        return t.alreadyHere;
      case "banned":
        return t.verdictBanned;
      case "refused":
        return reason(t, item.reason);
    }
  }
</script>

<div class="editor">
  <h1 class="title">{editing ? t.editTitle(editing) : t.addTitle}</h1>

  <div class="field">
    <label for="work-name">{t.nameLabel}</label>
    <div class="row">
      <input
        id="work-name"
        type="search"
        bind:value={name}
        oninput={onType}
        onkeydown={(e) => e.key === "Enter" && search()}
        placeholder={t.namePlaceholder}
        readonly={!!editing}
        autocomplete="off"
      />
      {#if !editing}
        <button class="button" onclick={search} disabled={searching || !name.trim()}>
          {searching ? t.searching : t.searchTags}
        </button>
      {/if}
    </div>
  </div>

  {#if existing}
    <p class="known">
      {t.alreadyFollowed(existing.name)}
      <button class="button quiet" onclick={() => (app.shelf = { kind: "edit", name: existing.name })}>{t.editIt}</button>
    </p>
  {/if}

  {#if searchFailed}
    <p class="error">{t.searchFailed}</p>
  {:else if hits && hits.length === 0}
    <p class="soft">{t.noTag(searchedFor)}</p>
  {:else if hits}
    <ul class="hits" aria-label={t.tagsLabel}>
      {#each hits as hit (hit.id)}
        <li>
          <label class:on={chosen.has(hit.id)}>
            <input type="checkbox" checked={chosen.has(hit.id)} onchange={() => toggle(hit)} />
            <span class="hit-name">{hit.name}</span>
            <span class="soft cat">{hit.category.join(" / ")}</span>
            <span class="soft n">
              {hit.wallpapers != null ? t.tagWallpapers(hit.wallpapers) : hit.sampled != null ? t.tagSampled(hit.sampled) : ""}
            </span>
          </label>
        </li>
      {/each}
    </ul>
  {/if}

  {#if chosen.size}
    <p class="chosen">
      <span class="soft">{t.chosenTags}{t.colon}</span>
      {#each [...chosen] as [id, hit] (id)}
        <span class="chip">
          {hit?.name ?? id}
          <a class="soft" href="https://wallhaven.cc/tag/{id}" target="_blank" rel="noreferrer">{id}</a>
          <button class="x" aria-label={t.remove} onclick={() => {
            const next = new Map(chosen);
            next.delete(id);
            chosen = next;
          }}>×</button>
        </span>
      {/each}
    </p>
  {/if}

  <fieldset class="kinds">
    <legend>{t.kindQuestion}</legend>
    {#each kinds as k (k)}
      <label class="kind" class:on={kind === k}>
        <input type="radio" name="kind" value={k} bind:group={kind} />
        <span>
          <strong>{t.kindLabel[k]}</strong>
          <span class="soft">{t.kindHelp[k]}</span>
        </span>
      </label>
    {/each}
  </fieldset>

  <div class="numbers">
    <label>{t.perRunLabel} <input type="number" min="1" max="24" bind:value={perRun} /></label>
    <label>{t.capLabel} <input type="number" min="1" max="500" bind:value={cap} /></label>
  </div>

  <section class="preview" aria-live="polite">
    <header>
      <h2>{t.previewTitle}</h2>
      <p class="soft">
        {#if previewState === "idle"}
          {t.previewWaiting}
        {:else if previewState === "failed"}
          {t.previewFailed}
        {:else if items.length === 0}
          {t.previewLoading}
        {:else}
          {t.previewCount(accepted, here, items.length - accepted - here)}
          {#if previewState === "loading"}<span class="dots" aria-hidden="true">…</span>{/if}
        {/if}
      </p>
    </header>
    {#if items.length}
      <ul class="items">
        {#each items as item (item.id)}
          <li class={item.verdict}>
            <a href="https://wallhaven.cc/w/{item.id}" target="_blank" rel="noreferrer">
              {#if item.thumb}<img src={item.thumb} alt="" loading="lazy" />{/if}
            </a>
            <p>
              {#if item.verdict !== "accepted"}<span class="verdict">{verdictText(item)}</span>{/if}
              <span class="soft">{size(lang, item.width, item.height)}</span>
            </p>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  {#if problems.length}
    <div class="problems" role="alert">
      {#each problems as p, i (i)}<p class="error">{problemText(p)}</p>{/each}
    </div>
  {/if}

  <footer>
    <button class="button primary" onclick={save} disabled={saving || !name.trim()}>
      {saving ? t.saving : editing ? t.save : t.addThis}
    </button>
    <button
      class="button quiet"
      onclick={() => (app.shelf = editing ? { kind: "work", name: editing } : { kind: "favourites" })}>{t.cancel}</button
    >
  </footer>
</div>

<style>
  .editor {
    max-width: 980px;
    display: grid;
    gap: 18px;
  }
  .title {
    font-size: 28px;
  }
  .field label,
  legend,
  .preview h2 {
    display: block;
    font: 600 13px/1.4 var(--sans);
    margin-bottom: 6px;
    padding: 0;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .row input {
    flex: 1;
    max-width: 440px;
    font-size: 15px;
  }

  .hits {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 264px;
    overflow: auto;
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .hits li + li {
    border-top: 1px solid var(--line);
  }
  .hits label {
    display: grid;
    grid-template-columns: auto 1fr auto auto;
    align-items: center;
    gap: 12px;
    padding: 7px 12px;
    cursor: pointer;
  }
  .hits label.on {
    background: var(--raised);
  }
  .hit-name {
    font-size: 14px;
  }
  .cat,
  .n {
    font-size: 12px;
  }
  .n {
    min-width: 92px;
    text-align: right;
  }

  .chosen {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 4px 2px 10px;
    border: 1px solid var(--line);
    border-radius: 999px;
  }
  .chip a {
    font-size: 12px;
  }
  .x {
    border: 0;
    background: none;
    color: var(--ink-soft);
    padding: 0 6px;
    font-size: 15px;
    line-height: 1;
  }
  .x:hover {
    color: var(--ink);
  }

  .kinds {
    border: 0;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }
  .kinds legend {
    grid-column: 1 / -1;
  }
  .kind {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 8px;
    cursor: pointer;
  }
  .kind.on {
    border-color: var(--accent);
    background: var(--raised);
  }
  .kind input {
    margin-top: 3px;
  }
  .kind span span {
    display: block;
    font-size: 12px;
    margin-top: 2px;
  }

  .numbers {
    display: flex;
    gap: 24px;
  }
  .numbers label {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .numbers input {
    width: 72px;
  }

  .preview header {
    display: flex;
    align-items: baseline;
    gap: 14px;
    margin-bottom: 10px;
  }
  .preview h2 {
    margin: 0;
    font-size: 15px;
  }
  .items {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 12px 10px;
  }
  .items img {
    display: block;
    width: 100%;
    aspect-ratio: 16 / 9;
    object-fit: cover;
    border-radius: 4px;
    background: var(--raised);
    animation: develop 500ms ease-out;
  }
  .items p {
    margin-top: 4px;
    font-size: 12px;
    line-height: 1.3;
    display: grid;
  }
  .items .refused img,
  .items .banned img {
    opacity: 0.32;
    filter: grayscale(0.85);
  }
  .items .accepted .verdict {
    color: var(--ink);
  }
  .items .refused .verdict,
  .items .banned .verdict {
    color: var(--ink);
    font-weight: 600;
  }
  .items .inCollection .verdict {
    color: var(--ink-soft);
  }

  footer {
    position: sticky;
    bottom: -40px;
    display: flex;
    gap: 8px;
    padding: 14px 0 6px;
    background: var(--ground);
    border-top: 1px solid var(--line);
  }
  .known {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: -8px;
  }
  .problems {
    display: grid;
    gap: 6px;
  }
</style>
