'use client';

import { fromFormValues, toFormValues } from '@/lib/love-map.ts';
import { getPath } from '@/lib/paths.ts';
import type { LoveTextMap } from '@/lib/types.ts';
import * as v from '@/lib/validate.ts';

export type FieldKind =
  | 'short'
  | 'long'
  | 'optLong'
  | 'key'
  | 'cardId'
  | 'art'
  | 'sort'
  | 'posInt'
  | 'sha256'
  | 'bool'
  | 'select'
  | 'loveShort'
  | 'loveLong'
  | 'readonly';

export interface Option {
  value: string | null;
  label: string;
}

export interface FieldDef {
  path: string;
  label: string;
  kind: FieldKind;
  /** Keys and ids: editable on create only (the server treats them as immutable). */
  immutable?: boolean;
  /** Options for `select` (a null value means "none"). */
  options?: Option[];
  help?: string;
}

export interface FieldContext {
  /** Current love-status keys with their Thai labels, in reading order. */
  loveStatuses: { key: string; label: string }[];
}

const NUMERIC: FieldKind[] = ['sort', 'posInt'];

/** Thai problem for one field, or null. */
export function checkField(def: FieldDef, value: unknown, ctx: FieldContext): string | null {
  switch (def.kind) {
    case 'short':
      return v.shortText(String(value ?? ''));
    case 'long':
      return v.longText(String(value ?? ''));
    case 'optLong':
      return v.optionalText((value as string | null) ?? null, v.LONG_TEXT_MAX);
    case 'key':
      return v.key(String(value ?? ''));
    case 'cardId':
      return v.cardId(String(value ?? ''));
    case 'art':
      return v.artPath((value as string | null) ?? null);
    case 'sort':
      return v.sortOrder(value as number);
    case 'posInt':
      return v.positiveInt(value as number);
    case 'sha256':
      return v.sha256(String(value ?? ''));
    case 'select':
      return def.options?.some((o) => o.value === value) ? null : 'ต้องเลือก';
    case 'loveShort':
    case 'loveLong': {
      const max = def.kind === 'loveShort' ? v.SHORT_TEXT_MAX : v.LONG_TEXT_MAX;
      const map = (value ?? {}) as LoveTextMap;
      for (const s of ctx.loveStatuses) {
        const problem = v.optionalText(map[s.key] ?? null, max);
        if (problem) return `${s.label}: ${problem}`;
      }
      return null;
    }
    default:
      return null;
  }
}

export function checkAll(defs: FieldDef[], record: unknown, ctx: FieldContext): Record<string, string> {
  const out: Record<string, string> = {};
  for (const def of defs) {
    const problem = checkField(def, getPath(record, def.path), ctx);
    if (problem) out[def.path] = problem;
  }
  return out;
}

interface FieldProps {
  def: FieldDef;
  value: unknown;
  ctx: FieldContext;
  creating: boolean;
  error?: string;
  onChange: (value: unknown) => void;
}

export function Field({ def, value, ctx, creating, error, onChange }: FieldProps) {
  const id = `f-${def.path.replace(/\./g, '-')}`;
  const locked = def.kind === 'readonly' || (def.immutable === true && !creating);
  const common = { id, disabled: locked, 'aria-invalid': error ? true : undefined };

  let input: React.ReactNode;
  switch (def.kind) {
    case 'long':
    case 'optLong':
      input = (
        <textarea
          {...common}
          rows={4}
          value={(value as string | null) ?? ''}
          onChange={(e) => onChange(def.kind === 'optLong' && e.target.value === '' ? null : e.target.value)}
        />
      );
      break;
    case 'art':
      input = (
        <input
          {...common}
          value={(value as string | null) ?? ''}
          placeholder="/cards/v3/<ชื่อ>.webp หรือเว้นว่าง = ไม่มีรูป"
          onChange={(e) => onChange(e.target.value === '' ? null : e.target.value)}
        />
      );
      break;
    case 'sort':
    case 'posInt':
      input = (
        <input
          {...common}
          inputMode="numeric"
          value={typeof value === 'number' && !Number.isNaN(value) ? String(value) : ''}
          onChange={(e) => onChange(v.parseIntField(e.target.value))}
        />
      );
      break;
    case 'bool':
      input = (
        <label className="check">
          <input {...common} type="checkbox" checked={value === true} onChange={(e) => onChange(e.target.checked)} />
          <span>ใช่</span>
        </label>
      );
      break;
    case 'select':
      input = (
        <select
          {...common}
          value={value === null ? '__null__' : String(value ?? '')}
          onChange={(e) => onChange(e.target.value === '__null__' ? null : e.target.value)}
        >
          {value === '' || value === undefined ? <option value="">— เลือก —</option> : null}
          {(def.options ?? []).map((o) => (
            <option key={o.value ?? '__null__'} value={o.value ?? '__null__'}>
              {o.label}
            </option>
          ))}
        </select>
      );
      break;
    case 'loveShort':
    case 'loveLong': {
      const keys = ctx.loveStatuses.map((s) => s.key);
      const form = toFormValues((value ?? {}) as LoveTextMap, keys);
      input = (
        <div className="love-grid">
          {ctx.loveStatuses.map((s) => {
            const sub = `${id}-${s.key}`;
            const set = (text: string) => onChange(fromFormValues({ ...form, [s.key]: text }, keys));
            return (
              <div key={s.key} className={(form[s.key] ?? '') === '' ? 'love-row empty' : 'love-row'}>
                <label htmlFor={sub}>
                  {s.label} <span className="muted small">{s.key}</span>
                </label>
                {def.kind === 'loveShort' ? (
                  <input id={sub} value={form[s.key] ?? ''} onChange={(e) => set(e.target.value)} placeholder="ยังไม่มีข้อความ" />
                ) : (
                  <textarea id={sub} rows={3} value={form[s.key] ?? ''} onChange={(e) => set(e.target.value)} placeholder="ยังไม่มีข้อความ" />
                )}
              </div>
            );
          })}
        </div>
      );
      break;
    }
    case 'readonly':
      input = <div className="readonly">{Array.isArray(value) ? value.join(', ') || '—' : String(value ?? '—')}</div>;
      break;
    default:
      input = <input {...common} value={String(value ?? '')} onChange={(e) => onChange(e.target.value)} />;
  }

  const counter =
    def.kind === 'short' || def.kind === 'long' || def.kind === 'optLong'
      ? `${v.codePoints(String(value ?? ''))}/${def.kind === 'short' ? v.SHORT_TEXT_MAX : v.LONG_TEXT_MAX}`
      : null;

  return (
    <div className={`field field-${def.kind}${NUMERIC.includes(def.kind) ? ' narrow' : ''}`}>
      <label htmlFor={id}>
        {def.label}
        {locked && def.kind !== 'readonly' ? <span className="muted small"> (แก้ไม่ได้)</span> : null}
        {counter ? <span className="muted small counter">{counter}</span> : null}
      </label>
      {input}
      {def.help ? <div className="muted small">{def.help}</div> : null}
      {error ? <div className="field-error">{error}</div> : null}
    </div>
  );
}
