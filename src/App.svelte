<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';
  import PluginList from './lib/PluginList.svelte';
  import SettingsDialog from './lib/SettingsDialog.svelte';
  import CreatorDialog from './lib/CreatorDialog.svelte';
  import { lang, translate } from './lib/i18n';
  import type {
    Overview,
    PluginView,
    PluginDirs,
    ProgressPayload,
    BatchCompletePayload,
    BatchProgressPayload,
    OverrideWarningPayload,
    Language
  } from './lib/types';

  let plugins: PluginView[] = [];
  let dirs: PluginDirs | null = null;
  let lastScanAt: number | null = null;
  let search = '';
  let filter = 'all';
  let silent = false;
  let selected: string[] = [];
  let batchProgress: BatchProgressPayload | null = null;
  let loading = true;
  let busy = false;
  let showSettings = false;
  let showCreator = false;
  let creatorSeen = false;
  let firstLoad = true;
  let error: string | null = null;
  let progress: Record<string, ProgressPayload> = {};
  let warnings: string[] = [];
  let batchSummary: string | null = null;
  let unlisteners: UnlistenFn[] = [];

  $: t = (key: string, params?: Record<string, string | number>) => translate($lang, key, params);
  $: categories = [...new Set(plugins.map((p) => p.category))].sort((a, b) => a.localeCompare(b));
  $: installedCount = plugins.filter((p) => p.installed).length;
  $: filtered = plugins.filter((p) => {
    if (filter === 'installed' && !p.installed) return false;
    if (filter === 'notInstalled' && p.installed) return false;
    if (filter.startsWith('cat:')) {
      if (p.category !== filter.slice(4)) return false;
    }
    const q = search.trim().toLowerCase();
    if (q) {
      const hay = `${p.name} ${p.category} ${t(p.descriptionKey)}`.toLowerCase();
      if (!hay.includes(q)) return false;
    }
    return true;
  });
  $: lastScanText = lastScanAt
    ? new Date(lastScanAt).toLocaleString($lang === 'de' ? 'de-DE' : 'en-US')
    : t('footer.neverScanned');

  onMount(async () => {
    unlisteners.push(
      await listen<ProgressPayload>('plugin-progress', (e) => {
        progress = { ...progress, [e.payload.id]: e.payload };
      })
    );
    unlisteners.push(
      await listen<OverrideWarningPayload>('override-warning', (e) => {
        warnings = [...warnings, t('warn.externalUrl', { url: e.payload.url })];
      })
    );
    unlisteners.push(
      await listen('scan-complete', () => {
        refresh();
      })
    );
    // Aktion (Install/Uninstall) ist backendseitig fertig -> Fortschrittsbalken entfernen
    unlisteners.push(
      await listen<string>('action-complete', (e) => {
        const np = { ...progress };
        delete np[e.payload];
        progress = np;
        refresh();
      })
    );
    unlisteners.push(
      await listen<BatchProgressPayload>('batch-progress', (e) => {
        batchProgress = e.payload;
      })
    );
    unlisteners.push(
      await listen<BatchCompletePayload>('batch-complete', (e) => {
        busy = false;
        selected = [];
        batchProgress = null;
        if (e.payload.kind === 'install') showCreator = true;
        batchSummary = t('batch.done', { ok: e.payload.ok.length, failed: e.payload.failed.length });
        if (e.payload.failed.length > 0) {
          error = e.payload.failed.map((f) => `${f.id}: ${f.error}`).join('\n');
        }
        refresh();
      })
    );
    await refresh();
  });

  onDestroy(() => {
    for (const u of unlisteners) u();
  });

  async function refresh(): Promise<void> {
    try {
      const ov = await invoke<Overview>('get_overview');
      plugins = ov.plugins;
      dirs = ov.dirs;
      lastScanAt = ov.lastScanAt;
      lang.set(ov.settings.language);
      silent = ov.settings.silentInstall;
      creatorSeen = ov.settings.creatorPopupSeen;
      if (firstLoad && !creatorSeen) {
        showCreator = true;
        firstLoad = false;
        invoke('set_creator_popup_seen', { seen: true }).catch(() => {});
      }
      error = null;
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function rescan(): Promise<void> {
    try {
      await invoke('rescan');
    } catch (e) {
      error = String(e);
    }
  }

  // Mehrfachauswahl: Plugin-ID toggeln
  function onToggle(e: CustomEvent<{ id: string }>): void {
    const id = e.detail?.id;
    if (!id) return;
    selected = selected.includes(id) ? selected.filter((x) => x !== id) : [...selected, id];
  }

  async function installSelected(): Promise<void> {
    if (selected.length === 0) return;
    busy = true;
    batchSummary = null;
    error = null;
    try {
      await invoke('install_selected', { ids: selected });
    } catch (e) {
      busy = false;
      error = String(e);
    }
  }

  // Fehler in einer Card -> Fortschrittsbalken zurücksetzen
  function onCardFailed(e: CustomEvent<{ id: string }>): void {
    const id = e.detail?.id;
    if (id) {
      const np = { ...progress };
      delete np[id];
      progress = np;
    }
    refresh();
  }

  async function saveSilent(): Promise<void> {
    try {
      await invoke('set_silent_install', { silent });
    } catch (e) {
      error = String(e);
      silent = !silent; // zurücksetzen bei Fehler
    }
  }

  async function uninstallSelected(): Promise<void> {
    if (selected.length === 0) return;
    busy = true;
    batchSummary = null;
    error = null;
    try {
      await invoke('uninstall_selected', { ids: selected });
    } catch (e) {
      busy = false;
      error = String(e);
    }
  }

  async function openDownloads(): Promise<void> {
    try {
      await invoke('open_downloads_dir');
    } catch (e) {
      error = String(e);
    }
  }

  async function openExternal(url: string): Promise<void> {
    try {
      await invoke('open_external_url', { url });
    } catch (e) {
      error = String(e);
    }
  }

  function onInstalled(): void {
    showCreator = true;
  }

  async function setLanguage(l: Language): Promise<void> {
    lang.set(l);
    try {
      await invoke('set_language', { language: l });
    } catch (e) {
      error = String(e);
    }
  }

  // --- Auswahl (filter-respektierend: nur sichtbare/gefundene Plugins) ---
  $: visibleIds = filtered.map((p) => p.id);

  function selectAllVisible(): void {
    selected = [...new Set([...selected, ...visibleIds])];
  }

  function unselectAllVisible(): void {
    selected = selected.filter((id) => !visibleIds.includes(id));
  }

  function invertSelection(): void {
    const set = new Set(selected);
    for (const id of visibleIds) {
      if (set.has(id)) set.delete(id);
      else set.add(id);
    }
    selected = [...set];
  }

  async function downloadSelected(): Promise<void> {
    if (selected.length === 0) return;
    busy = true;
    batchSummary = null;
    error = null;
    try {
      await invoke('download_selected', { ids: selected });
    } catch (e) {
      busy = false;
      error = String(e);
    }
  }

  async function onOpenFolder(e: CustomEvent<{ path: string }>): Promise<void> {
    try {
      await invoke('open_folder', { path: e.detail.path });
    } catch (err) {
      error = String(err);
    }
  }
</script>

<div class="window">
  <header class="header">
    <div class="title-block">
      <h1>{t('app.title')}</h1>
      <span class="subtitle">{t('app.subtitle')}</span>
    </div>
    <input class="search" type="search" placeholder={t('header.searchPlaceholder')} bind:value={search} />
    <select class="filter" bind:value={filter} aria-label="Filter">
      <option value="all">{t('header.filter.all')}</option>
      <option value="installed">{t('header.filter.installed')}</option>
      <option value="notInstalled">{t('header.filter.notInstalled')}</option>
      {#each categories as c}
        <option value="cat:{c}">{c}</option>
      {/each}
    </select>
    <div class="lang-switch" role="group" aria-label="Language">
      <button class:active={$lang === 'de'} on:click={() => setLanguage('de')}>DE</button>
      <button class:active={$lang === 'en'} on:click={() => setLanguage('en')}>EN</button>
    </div>
    <label class="silent-toggle" title={t('settings.silentHint')}>
      <input type="checkbox" bind:checked={silent} on:change={saveSilent} />
      {t('header.silent')}
    </label>
    <button class="settings-btn" on:click={() => (showSettings = true)}>{t('header.settings')}</button>
  </header>

  <div class="toolbar">
    <button class="tool" on:click={selectAllVisible} disabled={loading || visibleIds.length === 0}>
      {t('header.selectAllVisible')}
    </button>
    <button class="tool" on:click={unselectAllVisible} disabled={loading || visibleIds.length === 0}>
      {t('header.unselectAllVisible')}
    </button>
    <button class="tool" on:click={invertSelection} disabled={loading || visibleIds.length === 0}>
      {t('header.invertSelection')}
    </button>
    {#if selected.length > 0}
      <span class="sel-count">{t('header.selectedCount', { count: selected.length })}</span>
      <button class="batch primary" disabled={busy} on:click={installSelected}>
        {t('header.installSelected', { count: selected.length })}
      </button>
      <button class="batch danger" disabled={busy} on:click={uninstallSelected}>
        {t('header.uninstallSelected', { count: selected.length })}
      </button>
      <button class="batch" disabled={busy} on:click={downloadSelected}>
        {t('header.downloadSelected', { count: selected.length })}
      </button>
      <button class="clear-sel" on:click={() => (selected = [])}>{t('header.clearSelection')}</button>
    {/if}
  </div>

  {#if batchProgress && batchProgress.total > 0}
    {@const bp = batchProgress}
    <div class="batch-bar-row">
      <div class="batch-bar">
        <div class="fill" style="width: {(bp.done / bp.total) * 100}%"></div>
      </div>
      <span class="batch-label">
        {t(`batch.phase.${bp.phase}`)}: {bp.done}/{bp.total}
        {#if bp.currentId}
          — {plugins.find((p) => p.id === bp.currentId)?.name ?? bp.currentId}
        {/if}
      </span>
    </div>
  {/if}

  {#if error}
    <div class="banner error">
      <span>{t('app.error', { message: error })}</span>
      <button on:click={refresh}>{t('app.retry')}</button>
    </div>
  {/if}
  {#if batchSummary}
    <div class="banner info">{batchSummary}</div>
  {/if}
  {#each warnings as w}
    <div class="banner warn">{w}</div>
  {/each}

  <main class="content">
    {#if loading && plugins.length === 0}
      <p class="state">{t('app.loading')}</p>
    {:else}
      <PluginList
        plugins={filtered}
        {progress}
        {selected}
        {dirs}
        on:changed={refresh}
        on:failed={onCardFailed}
        on:toggle={onToggle}
        on:openfolder={onOpenFolder}
        on:installed={onInstalled}
      />
    {/if}
  </main>

  <footer class="footer">
    <span>{t('footer.installedCount', { installed: installedCount, total: plugins.length })}</span>
    <span>{t('footer.lastScan', { time: lastScanText })}</span>
    <button on:click={openDownloads} title={dirs ? `${dirs.cache}/downloads` : ''}>{t('footer.openDownloads')}</button>
    <span class="foot-links">
      <button class="foot-link" on:click={() => openExternal('https://www.patreon.com/cw/analogobsession')}>{t('footer.patreon')}</button>
      <button class="foot-link" on:click={() => openExternal('https://analogobsession.com/')}>{t('footer.website')}</button>
    </span>
    <button on:click={rescan} disabled={busy}>{t('footer.rescan')}</button>
  </footer>
</div>

{#if showCreator}
  <CreatorDialog on:close={() => (showCreator = false)} />
{/if}

{#if showSettings}
  <SettingsDialog
    {plugins}
    {dirs}
    {silent}
    on:close={() => (showSettings = false)}
    on:changed={refresh}
  />
{/if}

<style>
  :global(body) {
    margin: 0;
    font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
    background: #1c1c22;
    color: #e8e8ee;
  }
  .window {
    display: flex;
    flex-direction: column;
    height: 100vh;
    box-sizing: border-box;
  }
  .header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    background: #26262f;
    border-bottom: 1px solid #3a3a46;
    flex-wrap: wrap;
  }
  .title-block {
    display: flex;
    flex-direction: column;
    margin-right: 8px;
  }
  h1 {
    font-size: 17px;
    margin: 0;
  }
  .subtitle {
    font-size: 11px;
    color: #9a9aa8;
  }
  .search {
    flex: 1 1 160px;
    min-width: 120px;
    padding: 6px 10px;
    border-radius: 6px;
    border: 1px solid #3a3a46;
    background: #1c1c22;
    color: inherit;
  }
  .filter {
    padding: 6px 8px;
    border-radius: 6px;
    border: 1px solid #3a3a46;
    background: #1c1c22;
    color: inherit;
  }
  .lang-switch {
    display: flex;
    border: 1px solid #3a3a46;
    border-radius: 6px;
    overflow: hidden;
  }
  .lang-switch button {
    border: none;
    background: transparent;
    color: inherit;
    padding: 6px 10px;
    cursor: pointer;
  }
  .lang-switch button.active {
    background: #ff8c1a;
    color: #1c1c22;
    font-weight: 600;
  }
  button {
    padding: 6px 12px;
    border-radius: 6px;
    border: 1px solid #3a3a46;
    background: #33333f;
    color: inherit;
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    border-color: #ff8c1a;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .batch.danger {
    background: #4a2a2a;
  }
  .batch.primary {
    background: #ff8c1a;
    border-color: #ff8c1a;
    color: #1c1c22;
    font-weight: 600;
  }
  .clear-sel {
    font-size: 12px;
    padding: 5px 10px;
  }
  .silent-toggle {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: #c9c9d4;
    cursor: pointer;
    user-select: none;
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 14px;
    background: #20202a;
    border-bottom: 1px solid #3a3a46;
    flex-wrap: wrap;
  }
  .tool {
    font-size: 12px;
    padding: 4px 10px;
  }
  .sel-count {
    font-size: 12px;
    color: #ff8c1a;
    font-weight: 600;
    margin-left: 6px;
  }
  .content {
    flex: 1;
    overflow-y: auto;
    padding: 12px 14px;
  }
  .batch-bar-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 14px;
    background: #20202a;
    border-bottom: 1px solid #3a3a46;
  }
  .batch-bar {
    flex: 1;
    height: 8px;
    border-radius: 4px;
    background: #14141a;
    overflow: hidden;
  }
  .batch-bar .fill {
    height: 100%;
    background: #ff8c1a;
    transition: width 0.2s linear;
  }
  .batch-label {
    font-size: 11px;
    color: #9a9aa8;
    white-space: nowrap;
  }
  .state {
    text-align: center;
    color: #9a9aa8;
    margin-top: 60px;
  }
  .banner {
    padding: 8px 14px;
    font-size: 13px;
    display: flex;
    justify-content: space-between;
    gap: 12px;
    align-items: center;
    white-space: pre-line;
  }
  .banner.error {
    background: #5a2323;
  }
  .banner.warn {
    background: #5a4a23;
  }
  .banner.info {
    background: #23405a;
  }
  .footer {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 8px 14px;
    background: #26262f;
    border-top: 1px solid #3a3a46;
    font-size: 12px;
    color: #9a9aa8;
  }
  .footer button {
    font-size: 12px;
    padding: 4px 10px;
  }
  .footer button:last-child {
    margin-left: auto;
  }
  .foot-links {
    display: flex;
    gap: 6px;
    margin-left: auto;
  }
  .foot-link {
    color: #ff8c1a;
    border-color: #ff8c1a;
    background: transparent;
    font-size: 11px;
  }
</style>
