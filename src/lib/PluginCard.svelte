<script lang="ts">
  import { createEventDispatcher } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { lang, translate } from './i18n';
  import type { PluginView, PluginDirs, ProgressPayload } from './types';

  export let plugin: PluginView;
  export let progress: ProgressPayload | undefined = undefined;
  export let selected = false;
  export let dirs: PluginDirs | null = null;

  const dispatch = createEventDispatcher<{
    changed: { id: string };
    failed: { id: string };
    toggle: { id: string };
    openfolder: { path: string };
    installed: { id: string };
  }>();

  // Ordner, der im Finder geöffnet wird: erkanntes Format -> dessen Verzeichnis,
  // sonst Ziel-Ordner (User-Components)
  $: folderPath = plugin.installedFormats[0]?.path
    ? plugin.installedFormats[0].path.split('/').slice(0, -1).join('/')
    : dirs
      ? `${dirs.auUser}/${dirs.subfolder}`
      : '';

  let editingUrl = false;
  let urlInput = '';
  let actionError: string | null = null;
  let acting = false;

  $: t = (key: string, params?: Record<string, string | number>) => translate($lang, key, params);
  $: desc = t(plugin.descriptionKey);
  $: busy = acting || (progress !== undefined && progress.id === plugin.id);

  function startEdit(): void {
    urlInput = plugin.overrideUrl ?? '';
    editingUrl = true;
    actionError = null;
  }

  async function saveUrl(): Promise<void> {
    const url = urlInput.trim();
    if (!url) return;
    try {
      await invoke('set_url_override', { pluginId: plugin.id, url });
      editingUrl = false;
      dispatch('changed', { id: plugin.id });
    } catch (e) {
      actionError = String(e);
    }
  }

  async function removeOverride(): Promise<void> {
    try {
      await invoke('clear_url_override', { pluginId: plugin.id });
      editingUrl = false;
      dispatch('changed', { id: plugin.id });
    } catch (e) {
      actionError = String(e);
    }
  }

  async function install(): Promise<void> {
    acting = true;
    actionError = null;
    try {
      await invoke('install_plugin', { pluginId: plugin.id });
      dispatch('installed', { id: plugin.id });
    } catch (e) {
      actionError = String(e);
      dispatch('failed', { id: plugin.id });
    } finally {
      acting = false;
      dispatch('changed', { id: plugin.id });
    }
  }

  async function uninstall(): Promise<void> {
    acting = true;
    actionError = null;
    try {
      await invoke('uninstall_plugin', { pluginId: plugin.id });
    } catch (e) {
      actionError = String(e);
      dispatch('failed', { id: plugin.id });
    } finally {
      acting = false;
      dispatch('changed', { id: plugin.id });
    }
  }
</script>

<div class="card" class:installed={plugin.installed}>
  <div class="main-row">
    <div class="info">
      <div class="name-line">
        <input
          type="checkbox"
          class="sel"
          checked={selected}
          aria-label="auswählen"
          on:change={() => dispatch('toggle', { id: plugin.id })}
        />
        {#if plugin.image}
          <img class="thumb" src={plugin.image} alt={plugin.name} loading="lazy" />
        {/if}
        <span class="name">{plugin.name}</span>
        <span class="chip">{plugin.category}</span>
        {#if plugin.downloadKind}
          <span class="fmt">{plugin.downloadKind.toUpperCase()}</span>
        {/if}
        {#if plugin.installed}
          <span class="badge ok">{t('status.installed')}</span>
        {:else}
          <span class="badge">{t('status.notInstalled')}</span>
        {/if}
        {#each plugin.installedFormats as f}
          <span class="fmt">{f.format}</span>
        {/each}
        {#if plugin.installed && plugin.version}
          <span class="version">v{plugin.version}</span>
        {/if}
      </div>
      <p class="desc">{desc}</p>
      {#if plugin.overrideUrl}
        <p class="override">URL: {plugin.overrideUrl}</p>
      {/if}
    </div>
    <div class="actions">
      {#if plugin.installed}
        <button class="danger" disabled={busy} on:click={uninstall}>{t('action.uninstall')}</button>
      {:else if plugin.downloadKind}
        <button class="primary" disabled={busy} on:click={install}>{t('action.install')}</button>
      {:else}
        <button disabled title="—">—</button>
      {/if}
      <button class="icon" title={t('action.editUrl')} on:click={startEdit}>⚙</button>
      {#if folderPath}
        <button
          class="icon"
          title={t('action.openFolder', { path: folderPath })}
          on:click={() => dispatch('openfolder', { path: folderPath })}
        >
          <svg width="14" height="14" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
            <path d="M1.5 3A1.5 1.5 0 0 1 3 1.5h3l1.5 2H13A1.5 1.5 0 0 1 14.5 5v7A1.5 1.5 0 0 1 13 13.5H3A1.5 1.5 0 0 1 1.5 12V3z" />
          </svg>
        </button>
      {/if}
    </div>
  </div>

  {#if progress && progress.id === plugin.id}
    <div class="progress-row">
      <div class="bar" class:indeterminate={progress.percent < 0}>
        <div class="fill" style="width: {progress.percent < 0 ? 100 : progress.percent}%"></div>
      </div>
      <span class="phase">{t(`progress.${progress.phase}`)} {progress.percent >= 0 ? `${progress.percent}%` : ''}</span>
    </div>
  {/if}

  {#if actionError}
    <div class="card-error">
      <span>{actionError}</span>
      <button on:click={plugin.installed ? uninstall : install}>{t('action.retry')}</button>
    </div>
  {/if}

  {#if editingUrl}
    <div class="url-editor">
      <input type="url" placeholder="https://…" bind:value={urlInput} />
      <button class="primary" on:click={saveUrl}>{t('action.save')}</button>
      {#if plugin.overrideUrl}
        <button class="danger" on:click={removeOverride}>{t('action.removeOverride')}</button>
      {/if}
      <button on:click={() => (editingUrl = false)}>{t('action.cancel')}</button>
    </div>
  {/if}
</div>

<style>
  .card {
    border: 1px solid #3a3a46;
    border-radius: 10px;
    padding: 10px 12px;
    background: #232329;
  }
  .card.installed {
    border-color: #2f6b3a;
  }
  .main-row {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
  .info {
    min-width: 0;
  }
  .name-line {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .name {
    font-weight: 700;
    font-size: 15px;
  }
  .thumb {
    width: 40px;
    height: 40px;
    object-fit: cover;
    border-radius: 6px;
    flex-shrink: 0;
    background: #14141a;
  }
  .sel {
    width: 15px;
    height: 15px;
    accent-color: #ff8c1a;
    cursor: pointer;
    flex-shrink: 0;
  }
  .chip {
    font-size: 11px;
    background: #33333f;
    border-radius: 20px;
    padding: 2px 8px;
    color: #c9c9d4;
  }
  .badge {
    font-size: 11px;
    border-radius: 20px;
    padding: 2px 8px;
    background: #44444f;
    color: #c9c9d4;
  }
  .badge.ok {
    background: #2f6b3a;
    color: #eafff0;
  }
  .fmt {
    font-size: 10px;
    border: 1px solid #55556a;
    border-radius: 4px;
    padding: 1px 5px;
    color: #b9b9ff;
  }
  .version {
    font-size: 11px;
    color: #9a9aa8;
  }
  .desc {
    margin: 6px 0 0;
    font-size: 12.5px;
    color: #b9b9c6;
  }
  .override {
    margin: 4px 0 0;
    font-size: 11px;
    color: #e8c26a;
    word-break: break-all;
  }
  .actions {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    flex-shrink: 0;
  }
  .primary {
    background: #ff8c1a;
    border-color: #ff8c1a;
    color: #1c1c22;
    font-weight: 600;
  }
  .danger {
    background: #4a2a2a;
  }
  .icon {
    padding: 6px 9px;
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
  .progress-row {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 8px;
  }
  .bar {
    flex: 1;
    height: 8px;
    border-radius: 4px;
    background: #14141a;
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: #ff8c1a;
    transition: width 0.15s linear;
  }
  .bar.indeterminate .fill {
    animation: slide 1s infinite;
  }
  @keyframes slide {
    0% { margin-left: -40%; }
    100% { margin-left: 100%; }
  }
  .phase {
    font-size: 11px;
    color: #9a9aa8;
    white-space: nowrap;
  }
  .card-error {
    margin-top: 8px;
    padding: 6px 10px;
    border-radius: 6px;
    background: #5a2323;
    font-size: 12px;
    display: flex;
    justify-content: space-between;
    gap: 10px;
    align-items: center;
  }
  .url-editor {
    margin-top: 8px;
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .url-editor input {
    flex: 1 1 240px;
    padding: 6px 10px;
    border-radius: 6px;
    border: 1px solid #3a3a46;
    background: #1c1c22;
    color: inherit;
  }
</style>
