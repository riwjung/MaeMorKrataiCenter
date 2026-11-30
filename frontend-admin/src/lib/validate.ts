// Client-side checks that mirror the admin contract so the owner sees mistakes while typing.
// The server (backend/admin/src/master_data/validate) stays the authority; these never replace it.

export const SHORT_TEXT_MAX = 200;
export const LONG_TEXT_MAX = 2000;
export const SORT_ORDER_MAX = 10000;
export const KEY_PATTERN = /^[a-z][a-z0-9_]{0,39}$/;
export const CARD_ID_PATTERN = /^[a-z0-9]+(-[a-z0-9]+)*$/;
export const CARD_ID_MAX = 64;
export const ART_PATTERN = /^\/cards\/v3\/[a-z0-9-]+\.webp$/;
export const ART_MAX = 200;
export const SHA256_PATTERN = /^[0-9a-f]{64}$/;

/** A Thai message, or null when the value passes. */
export type Check = string | null;

/** Length in Unicode code points, as the server counts (Rust `chars().count()`). */
export function codePoints(value: string): number {
  let n = 0;
  for (const _ of value) n += 1;
  return n;
}

/** Contract ShortText / LongText: 1..max code points, one visible character, no control characters but newline. */
export function plainText(value: string, max: number): Check {
  if (value.length === 0) return 'ต้องกรอก';
  if (codePoints(value) > max) return `ยาวเกิน ${max.toLocaleString('en-US')} ตัวอักษร`;
  let visible = false;
  for (const ch of value) {
    const code = ch.codePointAt(0) ?? 0;
    if ((code < 0x20 && ch !== '\n') || code === 0x7f) return 'มีอักขระควบคุมที่ไม่อนุญาต';
    if (code > 0x20 && code !== 0x7f) visible = true;
  }
  return visible ? null : 'ต้องมีตัวอักษรที่มองเห็นอย่างน้อย 1 ตัว';
}

export const shortText = (value: string): Check => plainText(value, SHORT_TEXT_MAX);
export const longText = (value: string): Check => plainText(value, LONG_TEXT_MAX);

/** Optional text: null is allowed, a string must pass the text rule. */
export function optionalText(value: string | null, max: number): Check {
  return value === null ? null : plainText(value, max);
}

export function key(value: string): Check {
  return KEY_PATTERN.test(value) ? null : 'ใช้ a-z, 0-9, _ ขึ้นต้นด้วยตัวอักษร ยาวไม่เกิน 40';
}

export function cardId(value: string): Check {
  if (value.length > CARD_ID_MAX) return `ยาวเกิน ${CARD_ID_MAX} ตัว`;
  return CARD_ID_PATTERN.test(value) ? null : 'ใช้ a-z, 0-9 และ - คั่น เช่น the-fool';
}

export function artPath(value: string | null): Check {
  if (value === null) return null;
  if (value.length > ART_MAX) return `ยาวเกิน ${ART_MAX} ตัว`;
  return ART_PATTERN.test(value) ? null : 'รูปแบบต้องเป็น /cards/v3/<ชื่อ>.webp';
}

export function sortOrder(value: number): Check {
  if (!Number.isInteger(value)) return 'ต้องเป็นจำนวนเต็ม';
  return value >= 0 && value <= SORT_ORDER_MAX ? null : `ต้องอยู่ระหว่าง 0 ถึง ${SORT_ORDER_MAX}`;
}

export function positiveInt(value: number): Check {
  return Number.isInteger(value) && value >= 1 ? null : 'ต้องเป็นจำนวนเต็มตั้งแต่ 1';
}

export function sha256(value: string): Check {
  return SHA256_PATTERN.test(value) ? null : 'ต้องเป็น hex ตัวเล็ก 64 ตัว';
}

/**
 * Parse a number input. Returns NaN for anything that is not a plain integer string,
 * so the integer checks above report it.
 */
export function parseIntField(raw: string): number {
  const trimmed = raw.trim();
  return /^-?\d+$/.test(trimmed) ? Number(trimmed) : Number.NaN;
}
