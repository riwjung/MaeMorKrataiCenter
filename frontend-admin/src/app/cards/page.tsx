'use client';

import { Suspense } from 'react';
import { useAuth } from '@/components/auth.tsx';
import type { FieldDef } from '@/components/fields.tsx';
import { RecordEditor } from '@/components/RecordEditor.tsx';
import { ErrorBox, PageTitle, useLoad } from '@/components/ui.tsx';
import { CARD_ART_ORIGIN } from '@/lib/config.ts';
import { fromFormValues, missingKeys, toFormValues } from '@/lib/love-map.ts';
import { readingStatuses } from '@/lib/love-status.ts';
import type { CardWrite } from '@/lib/types.ts';

const FIELDS: FieldDef[] = [
  { path: 'id', label: 'รหัสไพ่ (id)', kind: 'cardId', immutable: true, help: 'เช่น the-fool ตั้งครั้งเดียว แก้ภายหลังไม่ได้' },
  { path: 'name', label: 'ชื่อไพ่', kind: 'short' },
  { path: 'keyword', label: 'คำสำคัญ', kind: 'short' },
  {
    path: 'art',
    label: 'รูปไพ่ (path)',
    kind: 'art',
    help: 'ไฟล์ต้องอยู่ใน frontend-client/public แล้ว ถ้าไพ่มีข้อมูลรูปอยู่ ต้องลบข้อมูลรูปก่อนจึงเปลี่ยนได้',
  },
  { path: 'sort_order', label: 'ลำดับ (0–10000)', kind: 'sort' },
  { path: 'meanings', label: 'ความหมายสั้นตามสถานะความรัก', kind: 'loveShort' },
  { path: 'details', label: 'คำอธิบายตามสถานะความรัก', kind: 'loveLong' },
];

function CardsEditor() {
  const { admin } = useAuth();
  const { data, error, reload } = useLoad(async () => {
    const [cards, config] = await Promise.all([admin.cards.list(), admin.readingConfig.get()]);
    return { cards, statuses: readingStatuses(config.love_statuses) };
  });
  if (error) return <ErrorBox error={error} onRetry={() => void reload()} />;
  if (!data) return <p className="muted">กำลังโหลด…</p>;
  const keys = data.statuses.map((s) => s.key);

  return (
    <RecordEditor<CardWrite>
      noun="ไพ่"
      items={data.cards}
      idOf={(c) => c.id}
      labelOf={(c) => `${c.name} (${c.id})`}
      param="id"
      ctx={{ loveStatuses: data.statuses }}
      fields={FIELDS}
      search={(c, q) => c.id.includes(q) || c.name.toLowerCase().includes(q) || c.keyword.toLowerCase().includes(q)}
      columns={[
        { label: 'ลำดับ', render: (c) => c.sort_order, className: 'num' },
        {
          label: 'รูป',
          render: (c) => (c.art ? <img className="thumb" src={`${CARD_ART_ORIGIN}${c.art}`} alt="" loading="lazy" /> : <span className="muted">—</span>),
        },
        { label: 'ไพ่', render: (c) => <><b>{c.name}</b><div className="muted small">{c.id}</div></> },
        { label: 'คำสำคัญ', render: (c) => c.keyword },
        {
          label: 'ขาดข้อความ',
          render: (c) => {
            const n = missingKeys(c.meanings, keys).length + missingKeys(c.details, keys).length;
            return n === 0 ? <span className="muted">ครบ</span> : <span className="warn">{n}</span>;
          },
          className: 'num',
        },
      ]}
      newRecord={() => ({
        id: '',
        name: '',
        keyword: '',
        art: null,
        meanings: fromFormValues({}, keys),
        details: fromFormValues({}, keys),
        sort_order: (data.cards.at(-1)?.sort_order ?? 0) + 1,
      })}
      prepare={(c) => ({
        ...c,
        meanings: fromFormValues(toFormValues(c.meanings, keys), keys),
        details: fromFormValues(toFormValues(c.details, keys), keys),
      })}
      create={(c) => admin.cards.create(c)}
      update={(id, c) => admin.cards.update(id, c)}
      remove={(id) => admin.cards.remove(id)}
      deleteNote={() => 'ลบได้เฉพาะไพ่ที่ไม่มีข้อมูลรูปและไม่มีไพ่รายวันแล้ว'}
      reload={reload}
    />
  );
}

export default function CardsPage() {
  return (
    <>
      <PageTitle note="ข้อความว่าง = ยังไม่มีข้อความสำหรับสถานะนั้น (ส่งเป็น null)">ไพ่</PageTitle>
      <Suspense fallback={<p className="muted">กำลังโหลด…</p>}>
        <CardsEditor />
      </Suspense>
    </>
  );
}
