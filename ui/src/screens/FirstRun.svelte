<!--
  The first run: a new user picks starter packs, then where the wallpapers go, then starts.
  The steps are numbered because they are a sequence.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "../lib/app.svelte";
  import { i18n } from "../lib/i18n/index.svelte";
  import { wallhavenThumb } from "../lib/i18n/format";
  import { ipc, problemsOf } from "../lib/ipc";
  import type { PackView } from "../lib/types";

  const t = $derived(i18n.t);
  let packs = $state<PackView[]>([]);
  let chosen = $state<Set<string>>(new Set());
  let step = $state<1 | 2>(1);
  let folder = $state<string | null>(null);
  let startWithSystem = $state(true);
  let starting = $state(false);
  let error = $state<string | null>(null);

  onMount(async () => {
    packs = await ipc.packs();
  });

  function toggle(id: string) {
    const next = new Set(chosen);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    chosen = next;
  }

  async function pick() {
    const picked = await ipc.pickFolder();
    if (picked) {
      folder = picked;
      error = null;
    }
  }

  async function start() {
    starting = true;
    error = null;
    try {
      await ipc.finishSetup([...chosen], folder, startWithSystem);
      app.info = await ipc.appInfo();
      app.page = "now";
    } catch (e) {
      console.error(e);
      const bad = problemsOf(e).some((p) => p.code === "folderUnusable");
      error = bad ? t.problem.folderUnusable : t.startFailed;
      starting = false;
    }
  }

  const works = (p: PackView) => (p.works.length > 6 ? [...p.works.slice(0, 6), "…"] : p.works).join(", ");
</script>

<div class="first">
  <header>
    <h1>{t.welcome}</h1>
    <p class="soft">{t.welcomeLine}</p>
    <ol class="steps">
      <li class:current={step === 1}><span>1</span>{t.stepPacks}</li>
      <li class:current={step === 2}><span>2</span>{t.stepFolder}</li>
    </ol>
  </header>

  {#if step === 1}
    <ul class="packs">
      {#each packs as pack (pack.id)}
        <li>
          <label class="pack" class:on={chosen.has(pack.id)}>
            <input type="checkbox" class="visually-hidden" checked={chosen.has(pack.id)} onchange={() => toggle(pack.id)} />
            <span class="strip">
              {#each pack.samples as id (id)}<img src={wallhavenThumb(id)} alt="" />{/each}
            </span>
            <span class="text">
              <span class="name">
                {pack.name}
                <span class="tick" aria-hidden="true">{chosen.has(pack.id) ? "✓" : ""}</span>
              </span>
              <span class="about">{pack.about}</span>
              <span class="soft list">{t.packWorks(pack.works.length)}{t.colon} {works(pack)}</span>
            </span>
          </label>
        </li>
      {/each}
    </ul>
    <footer>
      <p class="soft">{t.packsChosen(chosen.size)} {t.laterNote}</p>
      <button class="button primary" disabled={chosen.size === 0} onclick={() => (step = 2)}>{t.continue}</button>
    </footer>
  {:else}
    <section class="folder">
      <p class="path">{folder ?? app.info?.defaultImagesDir}</p>
      <p class="soft">{t.folderHelp}</p>
      <button class="button" onclick={pick}>{t.chooseFolder}</button>
      <label class="check">
        <input type="checkbox" bind:checked={startWithSystem} />
        <span>{t.startWithSystem}<span class="soft help">{t.startWithSystemHelp}</span></span>
      </label>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
    </section>
    <footer>
      <button class="button quiet" onclick={() => (step = 1)} disabled={starting}>{t.back}</button>
      <button class="button primary" onclick={start} disabled={starting}>{starting ? t.starting : t.start}</button>
    </footer>
  {/if}
</div>

<style>
  .first {
    max-width: 1080px;
    margin: 0 auto;
    padding: 40px 40px 32px;
    min-height: 100%;
    display: flex;
    flex-direction: column;
    gap: 26px;
  }
  h1 {
    font-size: 44px;
    font-weight: 600;
    letter-spacing: -0.01em;
    line-height: 1.1;
    margin-bottom: 10px;
  }
  header > p {
    font-size: 15px;
    max-width: 60ch;
  }
  .check {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    margin-top: 14px;
  }
  .help {
    display: block;
    font-size: 12px;
  }
  .steps {
    list-style: none;
    display: flex;
    gap: 26px;
    margin: 22px 0 0;
    padding: 0;
    color: var(--ink-soft);
  }
  .steps li {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .steps span {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border: 1px solid var(--line);
    border-radius: 50%;
    font-size: 12px;
  }
  .steps .current {
    color: var(--ink);
  }
  .steps .current span {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }

  .packs {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
    gap: 18px;
  }
  .pack {
    display: grid;
    align-content: start;
    gap: 10px;
    padding: 10px;
    border: 1px solid var(--line);
    border-radius: 10px;
    cursor: pointer;
    height: 100%;
  }
  .pack:hover {
    border-color: var(--ink-soft);
  }
  .pack.on {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
    background: var(--raised);
  }
  .pack:focus-within {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .strip {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 3px;
    border-radius: 5px;
    overflow: hidden;
  }
  .strip img {
    width: 100%;
    aspect-ratio: 3 / 4;
    object-fit: cover;
    display: block;
    background: var(--raised);
  }
  .text {
    display: grid;
    gap: 3px;
    padding: 0 4px 4px;
  }
  .name {
    display: flex;
    justify-content: space-between;
    font: 600 20px/1.2 var(--display);
  }
  .tick {
    color: var(--accent);
  }
  .list {
    font-size: 12px;
  }

  .folder {
    display: grid;
    gap: 10px;
    justify-items: start;
  }
  .path {
    font-size: 20px;
    word-break: break-all;
  }

  footer {
    margin-top: auto;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 14px;
    padding-top: 16px;
    border-top: 1px solid var(--line);
  }
  footer p {
    margin-right: auto;
  }
</style>
