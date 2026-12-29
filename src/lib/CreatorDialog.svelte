<script lang="ts">
  import { createEventDispatcher } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { lang, translate } from './i18n';

  const dispatch = createEventDispatcher<{ close: void }>();

  const LINKS = [
    { key: 'creator.patreon', url: 'https://www.patreon.com/cw/analogobsession' },
    { key: 'creator.website', url: 'https://analogobsession.com/' }
  ];

  $: t = (key: string, params?: Record<string, string | number>) => translate($lang, key, params);

  async function openLink(url: string): Promise<void> {
    try {
      await invoke('open_external_url', { url });
    } catch {
      /* Fehler im Popup ignorieren */
    }
  }
</script>

<div class="backdrop" on:click|self={() => dispatch('close')} role="presentation">
  <div class="dialog" role="dialog" aria-modal="true">
    <h2>{t('creator.title')}</h2>
    <p class="body">{t('creator.body')}</p>
    <div class="links">
      {#each LINKS as l}
        <button class="link" on:click={() => openLink(l.url)}>{t(l.key)}</button>
      {/each}
    </div>
    <p class="urls">
      {#each LINKS as l}
        <span class="url">{l.url}</span>
      {/each}
    </p>
    <div class="row">
      <button class="primary" on:click={() => dispatch('close')}>{t('creator.close')}</button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.6);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 20;
  }
  .dialog {
    width: min(460px, 90vw);
    background: #26262f;
    border: 1px solid #ff8c1a;
    border-radius: 12px;
    padding: 18px 20px;
    text-align: center;
  }
  h2 {
    margin: 0 0 10px;
    font-size: 17px;
    color: #ff8c1a;
  }
  .body {
    font-size: 13.5px;
    line-height: 1.5;
    color: #e8e8ee;
    white-space: pre-line;
    margin: 0 0 14px;
  }
  .links {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 10px;
  }
  .link {
    padding: 9px 12px;
    border-radius: 8px;
    border: 1px solid #ff8c1a;
    background: transparent;
    color: #ff8c1a;
    font-weight: 600;
    cursor: pointer;
    font-size: 13px;
  }
  .link:hover {
    background: #ff8c1a;
    color: #1c1c22;
  }
  .urls {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0 0 12px;
  }
  .url {
    font-size: 11px;
    color: #9a9aa8;
    word-break: break-all;
  }
  .row {
    display: flex;
    justify-content: center;
  }
  button {
    padding: 7px 16px;
    border-radius: 6px;
    border: 1px solid #3a3a46;
    background: #33333f;
    color: inherit;
    cursor: pointer;
  }
  .primary {
    background: #ff8c1a;
    border-color: #ff8c1a;
    color: #1c1c22;
    font-weight: 600;
  }
</style>
