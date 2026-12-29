import { writable } from 'svelte/store';
import de from '../i18n/de.json';
import en from '../i18n/en.json';
import type { Language } from './types';

const dicts: Record<Language, Record<string, unknown>> = { de, en };

/** Aktive Sprache – wird beim Start vom Backend (persistierte Einstellung) gesetzt. */
export const lang = writable<Language>('de');

function lookup(dict: Record<string, unknown>, key: string): string | undefined {
  let cur: unknown = dict;
  for (const part of key.split('.')) {
    if (cur === null || typeof cur !== 'object') return undefined;
    cur = (cur as Record<string, unknown>)[part];
  }
  return typeof cur === 'string' ? cur : undefined;
}

/** Uebersetzung eines Keys wie "status.installed"; {platzhalter} werden per params ersetzt. */
export function translate(language: Language, key: string, params?: Record<string, string | number>): string {
  const dict = dicts[language] ?? dicts.de;
  let text = lookup(dict, key) ?? lookup(dicts.de, key) ?? key;
  if (params) {
    for (const [k, v] of Object.entries(params)) {
      text = text.replaceAll(`{${k}}`, String(v));
    }
  }
  return text;
}
