'use client';

import { Suspense, useEffect, useState } from 'react';
import { useAuth } from '@/components/auth.tsx';
import { checkAll, Field, type FieldDef } from '@/components/fields.tsx';
import { RecordEditor } from '@/components/RecordEditor.tsx';
import { ErrorBox, PageTitle, useLoad } from '@/components/ui.tsx';
import { fromFormValues, toFormValues } from '@/lib/love-map.ts';
import { dailyStatuses } from '@/lib/love-status.ts';
import { getPath, setPath, stableJson } from '@/lib/paths.ts';
import type { AdminDailyDocument, DailyCardWrite, DailyMetadataWrite } from '@/lib/types.ts';

const ENTRY_FIELDS: FieldDef[] = [
  { path: 'card_id', label: 'ไพ่ (card_id)', kind: 'cardId', immutable: true },
  { path: 'name', label: 'ชื่อที่แสดง', kind: 'short' },
  {
    path: 'arcana',
    label: 'อาร์คานา',
    kind: 'select',
    options: [
      { value: 'major', label: 'major (ใหญ่)' },
      { value: 'minor', label: 'minor (เล็ก)' },
    ],
  },
  { path: 'reading_mode', label: 'reading_mode', kind: 'short' },
  { path: 'time_horizon', label: 'time_horizon', kind: 'short' },
  { path: 'orientation', label: 'orientation', kind: 'short' },
  { path: 'content_status', label: 'สถานะเนื้อหา', kind: 'short' },
  { path: 'approved_for_web', label: 'อนุมัติขึ้นเว็บแล้ว', kind: 'bool' },
  { path: 'missing_fields', label: 'ยังขาด (คำนวณโดยเซิร์ฟเวอร์)', kind: 'readonly' },
  { path: 'variants.summary_theme', label: 'ธีมสรุป (เว้นว่างได้)', kind: 'optLong' },
  { path: 'variants.overview_theme', label: 'ธีมภาพรวม (เว้นว่างได้)', kind: 'optLong' },
  { path: 'content.theme', label: 'ธีม', kind: 'long' },
  { path: 'content.overview', label: 'ภาพรวม', kind: 'long' },
  { path: 'content.work', label: 'การงาน', kind: 'long' },
  { path: 'content.money', label: 'การเงิน', kind: 'long' },
  { path: 'content.love_by_status', label: 'ความรักตามสถานะ', kind: 'loveLong' },
  { path: 'content.rabbit_message', label: 'ข้อความจากกระต่าย', kind: 'long' },
  { path: 'content.colors', label: 'สีมงคล', kind: 'short' },
  { path: 'content.affirmation', label: 'คำยืนยันพลังบวก', kind: 'long' },
  { path: 'sort_order', label: 'ลำดับ (0–10000)', kind: 'sort' },
];

const META_FIELDS: FieldDef[] = [
  { path: 'schema_version', label: 'schema_version', kind: 'posInt' },
  { path: 'status', label: 'สถานะชุดข้อมูล', kind: 'short' },
  { path: 'scope', label: 'ขอบเขต', kind: 'long' },
  { path: 'auto_fallback_to_general_or_spread', label: 'ถอยไปใช้คำทำนายทั่วไปอัตโนมัติ', kind: 'bool' },
];

function metaOf(doc: AdminDailyDocument): DailyMetadataWrite {
  return {
    schema_version: doc.schema_version,
    status: doc.status,
    scope: doc.scope,
    auto_fallback_to_general_or_spread: doc.auto_fallback_to_general_or_spread,
  };
}

function MetadataForm({ doc, reload }: { doc: AdminDailyDocument; reload: () => Promise<void> }) {
  const { admin } = useAuth();
  const original = metaOf(doc);
  const [form, setForm] = useState(original);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  const originalJson = stableJson(original);
  useEffect(() => setForm(JSON.parse(originalJson) as DailyMetadataWrite), [originalJson]);
  const dirty = stableJson(form) !== originalJson;

  async function save() {
    const problems = checkAll(META_FIELDS, form, { loveStatuses: [] });
    setErrors(problems);
    if (Object.keys(problems).length) return;
    setBusy(true);
    setError(null);
    try {
      await admin.daily.updateMetadata(form);
      await reload();
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }

  return (
    <details className="meta" open={open} onToggle={(e) => setOpen((e.target as HTMLDetailsElement).open)}>
      <summary>
        ข้อมูลชุดไพ่รายวัน · version <code>{doc.version}</code> · อัปเดต {doc.updated}
      </summary>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <p className="muted small">version และวันที่อัปเดตตั้งโดยเซิร์ฟเวอร์ (วันที่ตามเวลาไทย) ทุกครั้งที่แก้ไพ่รายวันหรือสถานะความรัก</p>
        {META_FIELDS.map((def) => (
          <Field
            key={def.path}
            def={def}
            ctx={{ loveStatuses: [] }}
            creating={false}
            value={getPath(form, def.path)}
            error={errors[def.path]}
            onChange={(value) => setForm((prev) => setPath(prev, def.path, value))}
          />
        ))}
        <ErrorBox error={error} />
        <div className="actions">
          <button type="submit" disabled={busy || !dirty}>
            {busy ? 'กำลังบันทึก…' : 'บันทึกข้อมูลชุด'}
          </button>
        </div>
      </form>
    </details>
  );
}

function DailyEditor() {
  const { admin } = useAuth();
  const { data, error, reload } = useLoad(async () => {
    const [doc, cards, config] = await Promise.all([admin.daily.get(), admin.cards.list(), admin.readingConfig.get()]);
    return { doc, cards, statuses: dailyStatuses(config.love_statuses) };
  });
  if (error) return <ErrorBox error={error} onRetry={() => void reload()} />;
  if (!data) return <p className="muted">กำลังโหลด…</p>;

  const keys = data.statuses.map((s) => s.key);
  const used = new Set(data.doc.cards.map((c) => c.card_id));
  const candidates = data.cards.filter((c) => !used.has(c.id));
  const names = new Map(data.cards.map((c) => [c.id, c.name]));
  const sample = data.doc.cards[0];

  return (
    <>
      <MetadataForm doc={data.doc} reload={reload} />
      <RecordEditor<DailyCardWrite>
        noun="ไพ่รายวัน"
        items={data.doc.cards}
        idOf={(c) => c.card_id}
        labelOf={(c) => `${c.name} (${c.card_id})`}
        param="id"
        ctx={{ loveStatuses: data.statuses }}
        fields={ENTRY_FIELDS.filter((f) => f.path !== 'card_id')}
        createFields={[
          {
            path: 'card_id',
            label: 'ไพ่',
            kind: 'select',
            options: candidates.map((c) => ({ value: c.id, label: `${c.name} (${c.id})` })),
            help: 'แสดงเฉพาะไพ่ที่ยังไม่มีไพ่รายวัน',
          },
        ]}
        search={(c, q) => c.card_id.includes(q) || c.name.toLowerCase().includes(q)}
        columns={[
          { label: 'ลำดับ', render: (c) => c.sort_order, className: 'num' },
          { label: 'ไพ่', render: (c) => <><b>{c.name}</b><div className="muted small">{c.card_id}</div></> },
          { label: 'อนุมัติ', render: (c) => (c.approved_for_web ? 'ใช่' : <span className="warn">ยัง</span>) },
          {
            label: 'ขาดข้อความ',
            render: (c) => {
              const n = (c.missing_fields ?? []).length;
              return n === 0 ? <span className="muted">ครบ</span> : <span className="warn">{n}</span>;
            },
            className: 'num',
          },
        ]}
        newRecord={() => ({
          card_id: '',
          name: '',
          arcana: 'major',
          reading_mode: sample?.reading_mode ?? '',
          time_horizon: sample?.time_horizon ?? '',
          orientation: sample?.orientation ?? '',
          content_status: sample?.content_status ?? '',
          approved_for_web: false,
          variants: { summary_theme: null, overview_theme: null },
          content: {
            theme: '',
            overview: '',
            work: '',
            money: '',
            love_by_status: fromFormValues({}, keys),
            rabbit_message: '',
            colors: '',
            affirmation: '',
          },
          sort_order: (data.doc.cards.at(-1)?.sort_order ?? 0) + 1,
        })}
        onFieldChange={(rec, path) => (path === 'card_id' && rec.name === '' ? { ...rec, name: names.get(rec.card_id) ?? '' } : rec)}
        prepare={(c) => {
          const { missing_fields: _ignored, ...rest } = c;
          return {
            ...rest,
            content: { ...rest.content, love_by_status: fromFormValues(toFormValues(rest.content.love_by_status, keys), keys) },
          };
        }}
        create={(c) => admin.daily.create(c)}
        update={(id, c) => admin.daily.update(id, c)}
        remove={(id) => admin.daily.remove(id)}
        reload={reload}
      />
    </>
  );
}

export default function DailyPage() {
  return (
    <>
      <PageTitle note="ทุกการเปลี่ยนแปลงจะเลื่อน version ของชุดไพ่รายวันเป็นวันที่วันนี้ (เวลาไทย)">ไพ่รายวัน</PageTitle>
      <Suspense fallback={<p className="muted">กำลังโหลด…</p>}>
        <DailyEditor />
      </Suspense>
    </>
  );
}
