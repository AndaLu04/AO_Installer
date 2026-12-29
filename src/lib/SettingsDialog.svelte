<script lang="ts">
  import { createEventDispatcher } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { lang, translate } from './i18n';
  import type { PluginView, PluginDirs, Language } from './types';

  export let plugins: PluginView[];
  export let dirs: PluginDirs | null;
  export let silent = false;

  const dispatch = createEventDispatcher<{ close: void; changed: void }>();

  let inputs: Record<string, string> = {};
  let message: string | null = null;
  let silentLocal = silent;

  async function saveSilent(): Promise<void> {
    try {
      await invoke('set_silent_install', { silent: silentLocal });
      silent = silentLocal;
      dispatch('changed');
    } catch (e) {
      message = String(e);
      silentLocal = !silentLocal;
    }
  }

  $: t = (key: string, params?: Record<string, string | number>) => translate($lang, key, params);

  function inputFor(p: PluginView): string {
    if (!(p.id in inputs)) inputs[p.id] = p.overrideUrl ?? '';
    return inputs[p.id];
  }

  async function saveUrl(p: PluginView): Promise<void> {
    const url = (inputs[p.id] ?? '').trim();
    try {
      if (url) {
        await invoke('set_url_override', { pluginId: p.id, url });
      } else {
        await invoke('clear_url_override', { pluginId: p.id });
      }
      message = null;
      dispatch('changed');
    } catch (e) {
      message = String(e);
    }
  }

  async function clearCache(): Promise<void> {
    try {
      await invoke('clear_cache');
      message = t('settings.cacheCleared');
    } catch (e) {
      message = String(e);
    }
  }

  async function openDir(path: string): Promise<void> {
    try {
      await invoke('open_folder', { path });
    } catch (e) {
      message = String(e);
    }
  }

  async function setLanguage(l: Language): Promise<void> {
    lang.set(l);
    try {
      await invoke('set_language', { language: l });
    } catch (e) {
      message = String(e);
    }
  }
</script>

<div class="backdrop" on:click|self={() => dispatch('close')} role="presentation">
  <div class="dialog" role="dialog" aria-modal="true">
    <h2>{t('settings.title')}</h2>

    <section>
      <h3>{t('settings.language')}</h3>
      <div class="lang-switch">
        <button class:active={$lang === 'de'} on:click={() => setLanguage('de')}>Deutsch</button>
        <button class:active={$lang === 'en'} on:click={() => setLanguage('en')}>English</button>
      </div>
    </section>

    <section>
      <h3>{t('settings.silent')}</h3>
      <label class="silent-row">
        <input type="checkbox" bind:checked={silentLocal} on:change={saveSilent} />
        {t('settings.silent')}
      </label>
      <p class="hint">{t('settings.silentHint')}</p>
    </section>

    <section>
      <h3>{t('settings.urls')}</h3>
      <p class="hint">{t('settings.urlsHint')}</p>
      <div class="url-list">
        {#each plugins as p (p.id)}
          <div class="url-row">
            <span class="pname">{p.name}</span>
            <input
              type="url"
              placeholder="https://…"
              value={inputFor(p)}
              on:input={(e) => (inputs[p.id] = e.currentTarget.value)}
            />
            <button on:click={() => saveUrl(p)}>{t('action.save')}</button>
          </div>
        {/each}
      </div>
    </section>

    <section>
      <h3>{t('settings.dirs')}</h3>
      {#if dirs}
        <p class="hint">{t('settings.dirsHint', { subfolder: dirs.subfolder })}</p>
        <dl class="dirs">
          <dt>AU (User)</dt><dd>{dirs.auUser}<button class="mini" on:click={() => openDir(dirs.auUser)}>{t('settings.openFolder')}</button></dd>
          <dt>AU (System)</dt><dd>{dirs.auSystem}<button class="mini" on:click={() => openDir(dirs.auSystem)}>{t('settings.openFolder')}</button></dd>
          <dt>VST3 (User)</dt><dd>{dirs.vst3User}<button class="mini" on:click={() => openDir(dirs.vst3User)}>{t('settings.openFolder')}</button></dd>
          <dt>VST3 (System)</dt><dd>{dirs.vst3System}<button class="mini" on:click={() => openDir(dirs.vst3System)}>{t('settings.openFolder')}</button></dd>
          <dt>AAX</dt><dd>{dirs.aax}<button class="mini" on:click={() => openDir(dirs.aax)}>{t('settings.openFolder')}</button></dd>
          <dt>Cache</dt><dd>{dirs.cache}<button class="mini" on:click={() => openDir(dirs.cache)}>{t('settings.openFolder')}</button></dd>
          <dt>Downloads</dt><dd>{dirs.cache}/downloads<button class="mini" on:click={() => openDir(`${dirs.cache}/downloads`)}>{t('settings.openFolder')}</button></dd>
        </dl>
      {/if}
    </section>

    <section class="row">
      <button on:click={clearCache}>{t('settings.clearCache')}</button>
      <button class="primary" on:click={() => dispatch('close')}>{t('settings.close')}</button>
    </section>

    {#if message}
      <p class="msg">{message}</p>
    {/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.55);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 10;
  }
  .dialog {
    width: min(640px, 92vw);
    max-height: 84vh;
    overflow-y: auto;
    background: #26262f;
    border: 1px solid #3a3a46;
    border-radius: 12px;
    padding: 16px 18px;
  }
  h2 {
    margin: 0 0 10px;
    font-size: 16px;
  }
  h3 {
    margin: 14px 0 6px;
    font-size: 13px;
    color: #c9c9d4;
  }
  .hint {
    font-size: 11.5px;
    color: #9a9aa8;
    margin: 0 0 8px;
  }
  .silent-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    cursor: pointer;
  }
  .lang-switch {
    display: flex;
    gap: 6px;
  }
  button {
    padding: 6px 12px;
    border-radius: 6px;
    border: 1px solid #3a3a46;
    background: #33333f;
    color: inherit;
    cursor: pointer;
  }
  button.active {
    background: #ff8c1a;
    color: #1c1c22;
    font-weight: 600;
  }
  .primary {
    background: #ff8c1a;
    border-color: #ff8c1a;
    color: #1c1c22;
    font-weight: 600;
  }
  .url-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .url-row {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .pname {
    width: 90px;
    font-size: 12px;
    flex-shrink: 0;
  }
  .url-row input {
    flex: 1;
    min-width: 0;
    padding: 5px 8px;
    border-radius: 6px;
    border: 1px solid #3a3a46;
    background: #1c1c22;
    color: inherit;
    font-size: 12px;
  }
  .dirs {
    margin: 0;
    font-size: 11.5px;
  }
  .dirs dt {
    color: #9a9aa8;
    margin-top: 4px;
  }
  .dirs dd {
    margin: 0;
    word-break: break-all;
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .mini {
    font-size: 10px;
    padding: 2px 7px;
    flex-shrink: 0;
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 16px;
  }
  .msg {
    font-size: 12px;
    color: #e8c26a;
  }
</style>
