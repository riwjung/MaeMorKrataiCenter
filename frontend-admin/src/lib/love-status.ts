// Love-status labels and orders for the two screens that use them.

import type { LoveStatusWrite } from './types.ts';

export function readingStatuses(list: LoveStatusWrite[]): { key: string; label: string }[] {
  return [...list]
    .sort((a, b) => a.reading_sort_order - b.reading_sort_order || (a.key < b.key ? -1 : 1))
    .map((s) => ({ key: s.key, label: s.reading_label }));
}

export function dailyStatuses(list: LoveStatusWrite[]): { key: string; label: string }[] {
  return [...list]
    .sort((a, b) => a.daily_sort_order - b.daily_sort_order || (a.key < b.key ? -1 : 1))
    .map((s) => ({ key: s.key, label: s.daily_label }));
}
