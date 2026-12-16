<!--
  Settings: one column of groups. Every change applies at once; a refused one shows why under
  its field, in the user's language.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { app } from "../lib/app.svelte";
  import { i18n } from "../lib/i18n/index.svelte";
  import { ipc, problemsOf } from "../lib/ipc";
  import type { DeepPartial, DownloadMode, Lang, Problem, RotationMode, Settings } from "../lib/types";

  const t = $derived(i18n.t);
  let settings = $state<Settings | null>(null);
  /** Problems by group. */
  let problems = $state<Record<string, Problem[]>>({});
  let newWord = $state("");
  let shortcut = $state("");

  onMount(async () => {
    settings = await ipc.settings();
    shortcut = settings.shortcuts.palette;
  });

  async function apply(group: string, patch: DeepPartial<Settings>) {
    try {
      settings = await ipc.updateSettings(patch);
      problems = { ...problems, [group]: [] };
      if ("language" in patch) {
        const info = await ipc.appInfo();
        i18n.lang = info.lang;
        app.info = info;
      }
    } catch (e) {
      problems = { ...problems, [group]: problemsOf(e) };
      // Show the saved values again.
      settings = await ipc.settings();
      shortcut = settings.shortcuts.palette;
    }
  }

  function problemText(p: Problem): string {
    const m = t.problem;
    switch (p.code) {
      case "zeroInterval":
        return m.zeroInterval;
      case "zeroResolution":
        return m.zeroResolution;
      case "noRatio":
        return m.noRatio;
      case "zeroRatio":
        return m.zeroRatio;
      case "ownFolder":
        return m.ownFolder;
      case "folderUnusable":
        return m.folderUnusable;
      case "shortcutTaken":
        return m.shortcutTaken;
      case "zero":
        return m.zero();
      case "capBelowPerRun":
        return m.capBelowPerRun();
      default:
        return m.other(p.message);
    }
  }

  const number = (e: Event) => Number((e.currentTarget as HTMLInputElement).value);

  function addWord() {
    const word = newWord.trim().toLowerCase();
    if (!settings || !word || settings.engine.blocklist.includes(word)) return;
    newWord = "";
    void apply("filters", { engine: { blocklist: [...settings.engine.blocklist, word] } });
  }

  function removeWord(word: string) {
    if (!settings) return;
    void apply("filters", { engine: { blocklist: settings.engine.blocklist.filter((w) => w !== word) } });
  }

  async function addFolder() {
    const folder = await ipc.pickFolder();
    if (!settings || !folder) return;
    void apply("folders", { local_folders: [...settings.local_folders, folder] });
  }

  function removeFolder(folder: string) {
    if (!settings) return;
    void apply("folders", { local_folders: settings.local_folders.filter((f) => f !== folder) });
  }

  /** "Super+Ctrl+W" as keycaps, the way Windows names the keys. */
  const keys = $derived(shortcut.split("+").map((k) => (k === "Super" ? "Win" : k)));

  let updateState = $state<"idle" | "checking" | "upToDate" | "failed" | "installing" | "notInstalled">("idle");

  async function checkUpdate() {
    updateState = "checking";
    try {
      app.update = await ipc.checkUpdate();
      updateState = app.update ? "idle" : "upToDate";
    } catch {
      updateState = "failed";
    }
  }

  async function installUpdate() {
    updateState = "installing";
    try {
      await ipc.installUpdate();
    } catch {
      updateState = "notInstalled";
    }
  }

  const updateText = $derived(
    {
      idle: app.update ? t.updateReady(app.update.version) + "." : "",
      checking: t.checking,
      upToDate: t.upToDate,
      failed: t.updateFailed,
      installing: t.updateInstalling,
      notInstalled: t.updateNotInstalled,
    }[updateState],
  );

  const modes: RotationMode[] = ["coordinated", "independent", "panorama"];
  const downloadModes: DownloadMode[] = ["automatic_with_summary", "automatic", "manual"];
  const languages: (Lang | null)[] = [null, "fr", "en"];
</script>

{#snippet errors(group: string)}
  {#each problems[group] ?? [] as p, i (i)}<p class="error" role="alert">{problemText(p)}</p>{/each}
{/snippet}

<div class="settings">
  {#if settings}
    {@const s = settings}
    <p class="soft note">{t.savedNote}</p>

    <section>
      <h2>{t.rotationGroup}</h2>
      <label class="line">
        <span>{t.everyLabel}</span>
        <input
          type="number"
          min="1"
          max="1440"
          value={s.rotation.interval_minutes}
          onchange={(e) => apply("rotation", { rotation: { interval_minutes: number(e) } })}
        />
        <span>{t.minutes(s.rotation.interval_minutes)}</span>
      </label>
      <label class="check">
        <input
          type="checkbox"
          checked={s.rotation.on_unlock}
          onchange={(e) => apply("rotation", { rotation: { on_unlock: e.currentTarget.checked } })}
        />
        <span>{t.onUnlock}</span>
      </label>
      <label class="check">
        <input
          type="checkbox"
          checked={s.rotation.transition}
          onchange={(e) => apply("rotation", { rotation: { transition: e.currentTarget.checked } })}
        />
        <span>{t.transition} <span class="soft help">{t.transitionHelp}</span></span>
      </label>
      {@render errors("rotation")}
    </section>

    <section>
      <h2>{t.screensGroup}</h2>
      {#each modes as mode (mode)}
        <label class="check">
          <input
            type="radio"
            name="mode"
            checked={s.rotation.mode === mode}
            onchange={() => apply("screens", { rotation: { mode } })}
          />
          <span>{t.modeLabel[mode]} <span class="soft help">{t.modeHelp[mode]}</span></span>
        </label>
      {/each}
    </section>

    <section>
      <h2>{t.downloadsGroup}</h2>
      {#each downloadModes as mode (mode)}
        <label class="check">
          <input
            type="radio"
            name="downloads"
            checked={s.downloads.mode === mode}
            onchange={() => apply("downloads", { downloads: { mode } })}
          />
          <span>{t.downloadModeLabel[mode]} <span class="soft help">{t.downloadModeHelp[mode]}</span></span>
        </label>
      {/each}
      <p class="soft help block">{t.schedule}</p>
      <div class="grid">
        <label for="per-run">{t.perRunDefault}</label>
        <input
          id="per-run"
          type="number"
          min="1"
          max="24"
          value={s.engine.defaults.per_run}
          onchange={(e) => apply("downloads", { engine: { defaults: { per_run: number(e) } } })}
        />
        <label for="cap">{t.capDefault}</label>
        <input
          id="cap"
          type="number"
          min="1"
          max="500"
          value={s.engine.defaults.cap}
          onchange={(e) => apply("downloads", { engine: { defaults: { cap: number(e) } } })}
        />
        <label for="min-fav">{t.minFavouritesLabel}</label>
        <input
          id="min-fav"
          type="number"
          min="0"
          max="1000"
          value={s.engine.defaults.min_favorites}
          onchange={(e) => apply("downloads", { engine: { defaults: { min_favorites: number(e) } } })}
        />
        <label for="min-w">{t.minResolutionLabel}</label>
        <span class="pair">
          <input
            id="min-w"
            type="number"
            min="1"
            value={s.engine.defaults.min_width}
            onchange={(e) => apply("downloads", { engine: { defaults: { min_width: number(e) } } })}
          />
          ×
          <input
            aria-label={t.minResolutionLabel}
            type="number"
            min="1"
            value={s.engine.defaults.min_height}
            onchange={(e) => apply("downloads", { engine: { defaults: { min_height: number(e) } } })}
          />
        </span>
        <span>{t.ratiosLabel}</span>
        <span>
          {s.engine.defaults.ratios.map((r) => `${r.width}:${r.height}`).join(", ")}
          <span class="soft help">{t.ratiosHelp}</span>
        </span>
        <span>{t.folderLabel}</span>
        <span class="pair">
          <code>{app.info?.imagesDir}</code>
          <button class="button quiet" onclick={() => ipc.act({ action: "open_folder" })}>{t.openFolder}</button>
        </span>
      </div>
      {@render errors("downloads")}
    </section>

    <section>
      <h2>{t.foldersGroup}</h2>
      <p class="soft help block">{t.foldersHelp}</p>
      {#if s.local_folders.length}
        <ul class="folders">
          {#each s.local_folders as folder (folder)}
            <li>
              <code>{folder}</code>
              <button class="x" aria-label={t.foldersRemove(folder)} onclick={() => removeFolder(folder)}>×</button>
            </li>
          {/each}
        </ul>
      {/if}
      <button class="button start" onclick={addFolder}>{t.foldersAdd}</button>
      {@render errors("folders")}
    </section>

    <section>
      <h2>{t.filtersGroup}</h2>
      <p class="soft help block">{t.blocklistHelp}</p>
      <ul class="words">
        {#each s.engine.blocklist as word (word)}
          <li>
            {word}
            <button class="x" aria-label={t.blocklistRemove(word)} onclick={() => removeWord(word)}>×</button>
          </li>
        {/each}
      </ul>
      <form
        class="pair"
        onsubmit={(e) => {
          e.preventDefault();
          addWord();
        }}
      >
        <input type="text" bind:value={newWord} placeholder={t.blocklistAdd} aria-label={t.blocklistAdd} />
        <button class="button" type="submit" disabled={!newWord.trim()}>{t.blocklistAdd}</button>
      </form>
      {@render errors("filters")}
    </section>

    <section>
      <h2>{t.shortcutGroup}</h2>
      <div class="grid">
        <label for="shortcut">{t.paletteShortcut}</label>
        <span class="pair">
          <input
            id="shortcut"
            type="text"
            bind:value={shortcut}
            onchange={() => apply("shortcut", { shortcuts: { palette: shortcut.trim() } })}
            spellcheck="false"
          />
          <span class="caps" aria-hidden="true">{#each keys as k, i (i)}<kbd>{k}</kbd>{/each}</span>
        </span>
      </div>
      {@render errors("shortcut")}
    </section>

    <section>
      <h2>{t.languageGroup}</h2>
      <select
        aria-label={t.languageGroup}
        value={s.language ?? ""}
        onchange={(e) => apply("language", { language: (e.currentTarget.value || null) as Lang | null })}
      >
        {#each languages as l (l ?? "system")}
          <option value={l ?? ""}>{l === null ? t.languageSystem : l === "fr" ? "Français" : "English"}</option>
        {/each}
      </select>
    </section>

    <section>
      <h2>{t.startupGroup}</h2>
      <label class="check">
        <input
          type="checkbox"
          checked={s.start_with_system}
          onchange={(e) => apply("startup", { start_with_system: e.currentTarget.checked })}
        />
        <span>{t.startWithSystem}</span>
      </label>
    </section>

    <section>
      <h2>{t.updatesGroup}</h2>
      <label class="check">
        <input
          type="checkbox"
          checked={s.check_updates}
          onchange={(e) => apply("updates", { check_updates: e.currentTarget.checked })}
        />
        <span>{t.checkUpdates}</span>
      </label>
      <div class="pair">
        {#if app.update}
          <button class="button primary" onclick={installUpdate} disabled={updateState === "installing"}>
            {t.updateInstall}
          </button>
        {:else}
          <button class="button" onclick={checkUpdate} disabled={updateState === "checking"}>{t.checkNow}</button>
        {/if}
        <span class="soft" role="status">{updateText}</span>
      </div>
      {@render errors("updates")}
    </section>

    <p class="soft about">{t.about(app.info?.version ?? "")}</p>
  {/if}
</div>

<style>
  .settings {
    max-width: 700px;
    margin: 0 auto;
    padding: 26px 32px 48px;
  }
  .note {
    margin-bottom: 8px;
  }
  section {
    display: grid;
    gap: 10px;
    padding: 20px 0;
    border-bottom: 1px solid var(--line);
  }
  h2 {
    font-size: 15px;
    margin-bottom: 2px;
  }
  .line,
  .pair {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .line input,
  .grid input[type="number"] {
    width: 84px;
  }
  .check {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }
  .check input {
    margin-top: 2px;
  }
  .help {
    display: block;
    font-size: 12px;
  }
  .help.block {
    max-width: 62ch;
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(180px, auto) 1fr;
    gap: 10px 18px;
    align-items: center;
  }
  code {
    font: 12px/1.4 var(--sans);
    color: var(--ink-soft);
    word-break: break-all;
  }
  .words {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .words li {
    display: inline-flex;
    align-items: center;
    padding: 2px 2px 2px 10px;
    border: 1px solid var(--line);
    border-radius: 999px;
  }
  .folders {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .folders li {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .start {
    justify-self: start;
  }
  .x {
    border: 0;
    background: none;
    color: var(--ink-soft);
    padding: 0 7px;
    font-size: 15px;
    line-height: 1;
  }
  .x:hover {
    color: var(--ink);
  }
  #shortcut {
    width: 170px;
  }
  .caps {
    display: inline-flex;
    gap: 4px;
  }
  select {
    justify-self: start;
  }
  .about {
    padding-top: 18px;
    font-size: 12px;
  }
</style>
