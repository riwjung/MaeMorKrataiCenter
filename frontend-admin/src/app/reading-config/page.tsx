'use client';

import { usePathname, useRouter, useSearchParams } from 'next/navigation';
import { Suspense } from 'react';
import { useAuth } from '@/components/auth.tsx';
import type { FieldDef, Option } from '@/components/fields.tsx';
import { RecordEditor } from '@/components/RecordEditor.tsx';
import { ErrorBox, Notice, PageTitle, useLoad } from '@/components/ui.tsx';
import type { AdminReadingConfig, CategoryWrite, LoveStatusWrite, PositionWrite, SituationWrite, SuggestionRecord } from '@/lib/types.ts';

const TABS = [
  { id: 'categories', label: 'หมวด' },
  { id: 'situations', label: 'สถานการณ์' },
  { id: 'suggestions', label: 'คำถามแนะนำ' },
  { id: 'positions', label: 'ตำแหน่งไพ่' },
  { id: 'love_statuses', label: 'สถานะความรัก' },
] as const;
type TabId = (typeof TABS)[number]['id'];

const nextSort = (list: { sort_order: number }[]) => Math.min(10000, Math.max(0, ...list.map((i) => i.sort_order)) + 1);
const byKey = (q: string, ...values: (string | null)[]) => values.some((v) => (v ?? '').toLowerCase().includes(q));

function ConfigEditor() {
  const { admin } = useAuth();
  const router = useRouter();
  const pathname = usePathname();
  const params = useSearchParams();
  const tabParam = params.get('tab');
  const tab: TabId = TABS.some((t) => t.id === tabParam) ? (tabParam as TabId) : 'categories';
  const { data, error, reload } = useLoad(() => admin.readingConfig.get());

  function openTab(id: TabId) {
    router.replace(`${pathname}?tab=${id}`, { scroll: false });
  }

  if (error) return <ErrorBox error={error} onRetry={() => void reload()} />;
  if (!data) return <p className="muted">กำลังโหลด…</p>;

  return (
    <>
      <div className="tabs" role="tablist">
        {TABS.map((t) => (
          <button
            key={t.id}
            type="button"
            role="tab"
            data-tab={t.id}
            aria-selected={t.id === tab}
            className={t.id === tab ? 'tab active' : 'tab'}
            onClick={() => openTab(t.id)}
          >
            {t.label} <span className="muted small">{data[t.id].length}</span>
          </button>
        ))}
      </div>
      <Tab key={tab} tab={tab} data={data} reload={reload} />
    </>
  );
}

function Tab({ tab, data, reload }: { tab: TabId; data: AdminReadingConfig; reload: () => Promise<void> }) {
  const { admin } = useAuth();
  const catName = new Map(data.categories.map((c) => [c.key, c.label]));
  const catLabel = (key: string | null) => (key === null ? <span className="muted">ไม่มีหมวด</span> : (catName.get(key) ?? key));
  const categoryOptions = (excludeLove: boolean): Option[] => [
    { value: null, label: 'ไม่มีหมวด (uncategorized)' },
    ...data.categories.filter((c) => !(excludeLove && c.key === 'love')).map((c) => ({ value: c.key, label: `${c.label} (${c.key})` })),
  ];
  const common = { param: 'key', ctx: { loveStatuses: [] }, reload };

  switch (tab) {
    case 'categories': {
      const fields: FieldDef[] = [
        { path: 'key', label: 'key', kind: 'key', immutable: true },
        { path: 'label', label: 'ชื่อหมวด', kind: 'short' },
        { path: 'icon', label: 'ไอคอน', kind: 'short' },
        { path: 'hint', label: 'คำอธิบายสั้น', kind: 'short' },
        { path: 'sort_order', label: 'ลำดับ', kind: 'sort' },
      ];
      return (
        <RecordEditor<CategoryWrite>
          {...common}
          noun="หมวด"
          items={data.categories}
          idOf={(c) => c.key}
          labelOf={(c) => `${c.label} (${c.key})`}
          fields={fields}
          columns={[
            { label: 'ลำดับ', render: (c) => c.sort_order, className: 'num' },
            { label: 'หมวด', render: (c) => <>{c.icon} <b>{c.label}</b><div className="muted small">{c.key}</div></> },
            { label: 'คำอธิบาย', render: (c) => c.hint },
          ]}
          newRecord={() => ({ key: '', label: '', icon: '', hint: '', sort_order: nextSort(data.categories) })}
          create={(c) => admin.categories.create(c)}
          update={(k, c) => admin.categories.update(k, c)}
          remove={(k) => admin.categories.remove(k)}
          deleteNote={(c) =>
            c.key === 'love'
              ? 'สถานการณ์ของหมวดความรักคือสถานะความรัก จะย้ายไปเป็น "ไม่มีหมวด" ส่วนสถานะความรักและข้อความยังอยู่ครบ (D10)'
              : 'สถานการณ์และคำถามแนะนำของหมวดนี้จะถูกย้ายไปเป็น "ไม่มีหมวด" ไม่ถูกลบ (D10)'
          }
        />
      );
    }
    case 'situations': {
      const fields: FieldDef[] = [
        { path: 'key', label: 'key', kind: 'key', immutable: true },
        { path: 'category', label: 'หมวด', kind: 'select', options: categoryOptions(true), help: 'สถานการณ์ของหมวดความรักจัดการที่แท็บ “สถานะความรัก”' },
        { path: 'label', label: 'ข้อความ', kind: 'short' },
        { path: 'sort_order', label: 'ลำดับ', kind: 'sort' },
      ];
      return (
        <RecordEditor<SituationWrite>
          {...common}
          noun="สถานการณ์"
          items={data.situations}
          idOf={(s) => s.key}
          labelOf={(s) => `${s.label} (${s.key})`}
          fields={fields}
          search={(s, q) => byKey(q, s.key, s.label, s.category)}
          columns={[
            { label: 'ลำดับ', render: (s) => s.sort_order, className: 'num' },
            { label: 'หมวด', render: (s) => catLabel(s.category) },
            { label: 'สถานการณ์', render: (s) => <><b>{s.label}</b><div className="muted small">{s.key}</div></> },
          ]}
          newRecord={() => ({ key: '', category: data.categories.find((c) => c.key !== 'love')?.key ?? null, label: '', sort_order: nextSort(data.situations) })}
          create={(s) => admin.situations.create(s)}
          update={(k, s) => admin.situations.update(k, s)}
          remove={(k) => admin.situations.remove(k)}
        />
      );
    }
    case 'suggestions': {
      const fields: FieldDef[] = [
        { path: 'id', label: 'id (เซิร์ฟเวอร์ตั้งให้)', kind: 'readonly' },
        { path: 'category', label: 'หมวด', kind: 'select', options: categoryOptions(false) },
        { path: 'text', label: 'คำถาม', kind: 'short' },
        { path: 'sort_order', label: 'ลำดับ', kind: 'sort' },
      ];
      return (
        <RecordEditor<SuggestionRecord>
          {...common}
          noun="คำถามแนะนำ"
          items={data.suggestions}
          idOf={(s) => s.id}
          labelOf={(s) => s.text}
          fields={fields}
          search={(s, q) => byKey(q, s.text, s.category, s.id)}
          columns={[
            { label: 'ลำดับ', render: (s) => s.sort_order, className: 'num' },
            { label: 'หมวด', render: (s) => catLabel(s.category) },
            { label: 'คำถาม', render: (s) => s.text },
          ]}
          newRecord={() => ({ id: '', category: data.categories[0]?.key ?? null, text: '', sort_order: nextSort(data.suggestions) })}
          create={({ category, text, sort_order }) => admin.suggestions.create({ category, text, sort_order })}
          update={(id, s) => admin.suggestions.update(id, s)}
          remove={(id) => admin.suggestions.remove(id)}
        />
      );
    }
    case 'positions': {
      const fields: FieldDef[] = [
        { path: 'key', label: 'key', kind: 'key', immutable: true },
        { path: 'label', label: 'ชื่อตำแหน่ง', kind: 'short' },
        { path: 'sort_order', label: 'ลำดับ', kind: 'sort' },
      ];
      return (
        <RecordEditor<PositionWrite>
          {...common}
          noun="ตำแหน่งไพ่"
          items={data.positions}
          idOf={(p) => p.key}
          labelOf={(p) => `${p.label} (${p.key})`}
          fields={fields}
          columns={[
            { label: 'ลำดับ', render: (p) => p.sort_order, className: 'num' },
            { label: 'ตำแหน่ง', render: (p) => <><b>{p.label}</b><div className="muted small">{p.key}</div></> },
          ]}
          newRecord={() => ({ key: '', label: '', sort_order: nextSort(data.positions) })}
          create={(p) => admin.positions.create(p)}
          update={(k, p) => admin.positions.update(k, p)}
          remove={(k) => admin.positions.remove(k)}
        />
      );
    }
    case 'love_statuses': {
      const fields: FieldDef[] = [
        { path: 'key', label: 'key', kind: 'key', immutable: true },
        { path: 'daily_label', label: 'ชื่อในหน้าไพ่รายวัน', kind: 'short' },
        { path: 'reading_label', label: 'ชื่อในหน้าดูไพ่ 3 ใบ', kind: 'short' },
        { path: 'daily_sort_order', label: 'ลำดับในหน้าไพ่รายวัน', kind: 'sort' },
        { path: 'reading_sort_order', label: 'ลำดับในหน้าดูไพ่ 3 ใบ', kind: 'sort' },
      ];
      const maxOf = (pick: (s: LoveStatusWrite) => number) => Math.min(10000, Math.max(0, ...data.love_statuses.map(pick)) + 1);
      return (
        <RecordEditor<LoveStatusWrite>
          {...common}
          noun="สถานะความรัก"
          items={data.love_statuses}
          idOf={(s) => s.key}
          labelOf={(s) => `${s.reading_label} (${s.key})`}
          fields={fields}
          columns={[
            { label: 'ลำดับ', render: (s) => `${s.reading_sort_order} / ${s.daily_sort_order}`, className: 'num' },
            { label: 'สถานะ', render: (s) => <><b>{s.reading_label}</b><div className="muted small">{s.key}</div></> },
            { label: 'ไพ่รายวัน', render: (s) => s.daily_label },
          ]}
          newRecord={() => ({
            key: '',
            daily_label: '',
            reading_label: '',
            daily_sort_order: maxOf((s) => s.daily_sort_order),
            reading_sort_order: maxOf((s) => s.reading_sort_order),
          })}
          create={(s) => admin.loveStatuses.create(s)}
          update={(k, s) => admin.loveStatuses.update(k, s)}
          remove={(k) => admin.loveStatuses.remove(k)}
          deleteNote={() => 'ลบได้เฉพาะเมื่อไม่มีข้อความของสถานะนี้ในไพ่และไพ่รายวันแล้ว การเปลี่ยนแปลงจะเลื่อน version ของไพ่รายวัน'}
          panelNote={<Notice>สถานะความรักใหม่จะยังไม่มีข้อความในไพ่ทุกใบ ต้องไปเติมที่หน้า “ไพ่” และ “ไพ่รายวัน”</Notice>}
        />
      );
    }
  }
}

export default function ReadingConfigPage() {
  return (
    <>
      <PageTitle note="ข้อมูลที่หน้าดูไพ่ 3 ใบใช้: หมวด สถานการณ์ คำถาม ตำแหน่ง และสถานะความรัก">ตั้งค่าการดูดวง</PageTitle>
      <Suspense fallback={<p className="muted">กำลังโหลด…</p>}>
        <ConfigEditor />
      </Suspense>
    </>
  );
}
