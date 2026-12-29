<script lang="ts">
  import PluginCard from './PluginCard.svelte';
  import { lang, translate } from './i18n';
  import type { PluginView, PluginDirs, ProgressPayload } from './types';

  export let plugins: PluginView[];
  export let progress: Record<string, ProgressPayload>;
  export let selected: string[] = [];
  export let dirs: PluginDirs | null = null;

  $: t = (key: string, params?: Record<string, string | number>) => translate($lang, key, params);
</script>

<div class="list">
  {#each plugins as p (p.id)}
    <PluginCard
      plugin={p}
      progress={progress[p.id]}
      selected={selected.includes(p.id)}
      {dirs}
      on:changed
      on:failed
      on:toggle
      on:openfolder
      on:installed
    />
  {:else}
    <p class="empty">{t('app.empty')}</p>
  {/each}
</div>

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .empty {
    text-align: center;
    color: #9a9aa8;
    margin-top: 60px;
  }
</style>
