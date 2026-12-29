// Gemeinsame Typen zwischen Svelte-Frontend und Rust-Backend (serde rename_all = "camelCase")

export type Language = 'de' | 'en';

export interface FormatHit {
  format: 'AU' | 'VST3' | 'AAX';
  path: string;
  version: string | null;
}

export interface PluginStatus {
  id: string;
  installed: boolean;
  formats: FormatHit[];
  version: string | null;
}

export type DownloadKind = 'zip' | 'pkg';

export interface PluginView {
  id: string;
  name: string;
  category: string;
  descriptionKey: string;
  image: string | null;
  downloadKind: DownloadKind | null;
  downloadFormats: string[];
  overrideUrl: string | null;
  installed: boolean;
  installedFormats: FormatHit[];
  version: string | null;
}

export interface PluginDirs {
  subfolder: string;
  auUser: string;
  auSystem: string;
  vst3User: string;
  vst3System: string;
  aax: string;
  cache: string;
  config: string;
}

export interface Settings {
  language: Language;
  silentInstall: boolean;
  creatorPopupSeen: boolean;
}

export interface Overview {
  plugins: PluginView[];
  settings: Settings;
  dirs: PluginDirs;
  lastScanAt: number | null; // epoch millis
}

export type Phase = 'download' | 'extract' | 'copy' | 'installer' | 'install' | 'delete';

export interface ProgressPayload {
  id: string;
  phase: Phase;
  percent: number; // 0..100, -1 = indeterminate
  message?: string;
}

export interface BatchCompletePayload {
  kind: 'install' | 'uninstall';
  ok: string[];
  failed: { id: string; error: string }[];
}

export interface BatchProgressPayload {
  kind: string;
  phase: 'download' | 'install' | 'uninstall';
  done: number;
  total: number;
  currentId: string | null;
}

export interface OverrideWarningPayload {
  id: string;
  url: string;
}
