'use client';

import { usePathname, useRouter, useSearchParams } from 'next/navigation';
import { useEffect, useMemo, useState, type ReactNode } from 'react';
import { getPath, setPath, stableJson } from '@/lib/paths.ts';
import { checkAll, Field, type FieldContext, type FieldDef } from './fields.tsx';
import { ErrorBox } from './ui.tsx';

export interface Column<T> {
  label: string;
  render: (item: T) => ReactNode;
  className?: string;
}

export interface RecordEditorProps<T> {
  /** Thai name of one record, used in buttons and dialogs ("ไพ่", "ตำแหน่ง"). */
  noun: string;
  items: T[];
  idOf: (item: T) => string;
  labelOf: (item: T) => string;
  columns: Column<T>[];
  fields: FieldDef[];
  /** Extra fields shown only when creating (for example a card picker). */
  createFields?: FieldDef[];
  ctx: FieldContext;
  /** Query-string parameter that holds the selected id, so a selection survives reload. */
  param: string;
  newRecord?: () => T;
  /** Adjust the record after a field changes (for example copy the card's art). */
  onFieldChange?: (record: T, path: string) => T;
  /** Normalize before sending (for example send every love-status key). */
  prepare?: (record: T) => T;
  create?: (record: T) => Promise<T | void>;
  update: (id: string, record: T) => Promise<unknown>;
  remove?: (id: string) => Promise<unknown>;
  deleteNote?: (item: T) => string | null;
  /** Called after every successful write; must refetch from the server. */
  reload: () => Promise<void>;
  search?: (item: T, query: string) => boolean;
  panelNote?: ReactNode;
}

const NEW = '__new__';

export function RecordEditor<T>(props: RecordEditorProps<T>) {
  const { items, idOf, param, ctx } = props;
  const router = useRouter();
  const pathname = usePathname();
  const params = useSearchParams();
  const selected = params.get(param);
  const creating = selected === NEW;

  const current = useMemo(() => {
    if (creating) return props.newRecord?.() ?? null;
    return items.find((i) => idOf(i) === selected) ?? null;
  }, [creating, selected, items]);

  const [form, setForm] = useState<T | null>(current);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [saveError, setSaveError] = useState<unknown>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [query, setQuery] = useState('');

  useEffect(() => {
    setForm(current);
    setErrors({});
    setSaveError(null);
  }, [current]);

  const dirty = form !== null && current !== null && stableJson(form) !== stableJson(current);

  useEffect(() => {
    if (!dirty) return;
    const warn = (e: BeforeUnloadEvent) => {
      e.preventDefault();
    };
    window.addEventListener('beforeunload', warn);
    return () => window.removeEventListener('beforeunload', warn);
  }, [dirty]);

  function select(id: string | null) {
    if (dirty && !window.confirm('มีการแก้ไขที่ยังไม่บันทึก ต้องการทิ้งการแก้ไขหรือไม่?')) return;
    const next = new URLSearchParams(params.toString());
    if (id === null) next.delete(param);
    else next.set(param, id);
    setSaved(null);
    const qs = next.toString();
    router.replace(qs ? `${pathname}?${qs}` : pathname, { scroll: false });
  }

  const allFields = creating ? [...(props.createFields ?? []), ...props.fields] : props.fields;

  async function save() {
    if (!form) return;
    const record = props.prepare ? props.prepare(form) : form;
    const problems = checkAll(allFields, record, ctx);
    setErrors(problems);
    if (Object.keys(problems).length > 0) return;
    setBusy(true);
    setSaveError(null);
    try {
      if (creating) {
        const created = await props.create?.(record);
        await props.reload();
        const newId = created ? idOf(created) : idOf(record);
        setSaved(`เพิ่ม${props.noun}แล้ว`);
        const next = new URLSearchParams(params.toString());
        next.set(param, newId);
        router.replace(`${pathname}?${next.toString()}`, { scroll: false });
      } else if (selected) {
        await props.update(selected, record);
        await props.reload();
        setSaved('บันทึกแล้ว');
      }
    } catch (e) {
      setSaveError(e);
    } finally {
      setBusy(false);
    }
  }

  async function remove() {
    if (!current || !selected || !props.remove) return;
    const note = props.deleteNote?.(current);
    const question = `ลบ${props.noun} "${props.labelOf(current)}" ใช่ไหม?${note ? `\n\n${note}` : ''}`;
    if (!window.confirm(question)) return;
    setBusy(true);
    setSaveError(null);
    try {
      await props.remove(selected);
      await props.reload();
      const next = new URLSearchParams(params.toString());
      next.delete(param);
      setSaved(null);
      router.replace(next.toString() ? `${pathname}?${next.toString()}` : pathname, { scroll: false });
    } catch (e) {
      setSaveError(e);
    } finally {
      setBusy(false);
    }
  }

  const visible = query && props.search ? items.filter((i) => props.search?.(i, query.trim().toLowerCase())) : items;

  return (
    <div className="editor">
      <section className="list">
        <div className="list-tools">
          {props.search ? (
            <input className="search" placeholder="ค้นหา…" value={query} onChange={(e) => setQuery(e.target.value)} />
          ) : null}
          <span className="muted small">{visible.length} รายการ</span>
          {props.create ? (
            <button type="button" onClick={() => select(NEW)}>
              + เพิ่ม{props.noun}
            </button>
          ) : null}
        </div>
        <div className="table-wrap">
          <table>
            <thead>
              <tr>
                {props.columns.map((c) => (
                  <th key={c.label} className={c.className}>
                    {c.label}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {visible.map((item) => {
                const id = idOf(item);
                return (
                  <tr key={id} className={id === selected ? 'selected' : undefined} onClick={() => select(id)}>
                    {props.columns.map((c) => (
                      <td key={c.label} className={c.className}>
                        {c.render(item)}
                      </td>
                    ))}
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </section>

      <section className="panel" aria-live="polite">
        {form === null ? (
          <p className="muted">{selected && !creating ? `ไม่พบ${props.noun}นี้ อาจถูกลบไปแล้ว` : `เลือก${props.noun}จากตารางเพื่อแก้ไข`}</p>
        ) : (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void save();
            }}
          >
            <div className="panel-head">
              <h2>{creating ? `เพิ่ม${props.noun}ใหม่` : props.labelOf(form)}</h2>
              <button type="button" className="ghost" onClick={() => select(null)}>
                ปิด
              </button>
            </div>
            {props.panelNote}
            {allFields.map((def) => (
              <Field
                key={def.path}
                def={def}
                ctx={ctx}
                creating={creating}
                value={getPath(form, def.path)}
                error={errors[def.path]}
                onChange={(value) =>
                  setForm((prev) => {
                    if (prev === null) return prev;
                    const next = setPath(prev, def.path, value);
                    return props.onFieldChange ? props.onFieldChange(next, def.path) : next;
                  })
                }
              />
            ))}
            {Object.keys(errors).length > 0 ? <div className="error">มีช่องที่ต้องแก้ {Object.keys(errors).length} ช่อง</div> : null}
            <ErrorBox error={saveError} />
            {saved && !dirty ? <div className="ok">{saved}</div> : null}
            <div className="actions">
              <button type="submit" disabled={busy || (!creating && !dirty)}>
                {busy ? 'กำลังบันทึก…' : creating ? `เพิ่ม${props.noun}` : 'บันทึก'}
              </button>
              {dirty ? (
                <button type="button" className="ghost" disabled={busy} onClick={() => setForm(current)}>
                  ยกเลิกการแก้ไข
                </button>
              ) : null}
              {!creating && props.remove ? (
                <button type="button" className="danger" disabled={busy} onClick={() => void remove()}>
                  ลบ
                </button>
              ) : null}
            </div>
            {!creating ? (
              <p className="muted small">
                ถ้ามีคนอื่นแก้รายการนี้พร้อมกัน การบันทึกครั้งหลังสุดจะทับของเดิม (D06) ข้อมูลในตารางโหลดใหม่จากเซิร์ฟเวอร์ทุกครั้งหลังบันทึก
              </p>
            ) : null}
          </form>
        )}
      </section>
    </div>
  );
}
