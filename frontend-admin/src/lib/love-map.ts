// Love-status text maps: form strings <-> wire maps.
// The wire format uses null for "no text"; a form field left empty means null.

import type { LoveTextMap } from './types.ts';

/** One form string per current love status, in the given order. Missing or null -> "". */
export function toFormValues(map: LoveTextMap, statusKeys: readonly string[]): Record<string, string> {
  const out: Record<string, string> = {};
  for (const k of statusKeys) out[k] = map[k] ?? '';
  return out;
}

/** Back to the wire map: every current status key, empty string -> null. Unknown keys are dropped. */
export function fromFormValues(values: Record<string, string>, statusKeys: readonly string[]): LoveTextMap {
  const out: LoveTextMap = {};
  for (const k of statusKeys) {
    const v = values[k] ?? '';
    out[k] = v === '' ? null : v;
  }
  return out;
}

/** Status keys whose text is null or missing. */
export function missingKeys(map: LoveTextMap, statusKeys: readonly string[]): string[] {
  return statusKeys.filter((k) => map[k] === null || map[k] === undefined);
}
