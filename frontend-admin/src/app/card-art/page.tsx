'use client';

import { Suspense } from 'react';
import { useAuth } from '@/components/auth.tsx';
import type { FieldDef } from '@/components/fields.tsx';
import { RecordEditor } from '@/components/RecordEditor.tsx';
import { ErrorBox, Notice, PageTitle, useLoad } from '@/components/ui.tsx';
import { CARD_ART_ORIGIN } from '@/lib/config.ts';
import type { CardArtWrite } from '@/lib/types.ts';

const FIELDS: FieldDef[] = [
  { path: 'art', label: 'รูปไพ่ (ต้องตรงกับรูปของไพ่)', kind: 'readonly' },
  { path: 'width', label: 'กว้าง (px)', kind: 'posInt' },
  { path: 'height', label: 'สูง (px)', kind: 'posInt' },
  { path: 'renderedWidth', label: 'กว้างตอนแสดง (px)', kind: 'posInt' },
  { path: 'renderedHeight', label: 'สูงตอนแสดง (px)', kind: 'posInt' },
  { path: 'sha256', label: 'sha256 ของไฟล์', kind: 'sha256' },
  { path: 'bytes', label: 'ขนาดไฟล์ (bytes)', kind: 'posInt' },
];

function CardArtEditor() {
  const { admin } = useAuth();
  const { data, error, reload } = useLoad(async () => {
    const [art, cards] = await Promise.all([admin.cardArt.list(), admin.cards.list()]);
    return { art: art.cards, cards };
  });
  if (error) return <ErrorBox error={error} onRetry={() => void reload()} />;
  if (!data) return <p className="muted">กำลังโหลด…</p>;

  const withEntry = new Set(data.art.map((a) => a.id));
  const candidates = data.cards.filter((c) => c.art !== null && !withEntry.has(c.id));
  const cardArt = new Map(data.cards.map((c) => [c.id, c.art]));

  return (
    <RecordEditor<CardArtWrite>
      noun="ข้อมูลรูป"
      items={data.art}
      idOf={(a) => a.id}
      labelOf={(a) => a.id}
      param="id"
      ctx={{ loveStatuses: [] }}
      fields={FIELDS}
      createFields={[
        {
          path: 'id',
          label: 'ไพ่',
          kind: 'select',
          options: candidates.map((c) => ({ value: c.id, label: `${c.name} (${c.id})` })),
          help: candidates.length === 0 ? 'ทุกไพ่ที่มีรูปมีข้อมูลรูปแล้ว' : 'แสดงเฉพาะไพ่ที่มีรูปแต่ยังไม่มีข้อมูลรูป',
        },
      ]}
      search={(a, q) => a.id.includes(q)}
      columns={[
        { label: 'รูป', render: (a) => <img className="thumb" src={`${CARD_ART_ORIGIN}${a.art}`} alt="" loading="lazy" /> },
        { label: 'ไพ่', render: (a) => a.id },
        { label: 'ขนาด', render: (a) => `${a.width}×${a.height}` },
        { label: 'แสดง', render: (a) => `${a.renderedWidth}×${a.renderedHeight}` },
        { label: 'ไฟล์', render: (a) => `${(a.bytes / 1024).toFixed(0)} KB`, className: 'num' },
      ]}
      newRecord={() => ({ id: '', art: '', width: 600, height: 1000, renderedWidth: 600, renderedHeight: 1000, sha256: '', bytes: 1 })}
      onFieldChange={(rec, path) => (path === 'id' ? { ...rec, art: cardArt.get(rec.id) ?? '' } : rec)}
      create={(a) => admin.cardArt.create(a)}
      update={(id, a) => admin.cardArt.update(id, a)}
      remove={(id) => admin.cardArt.remove(id)}
      panelNote={<Notice>เปลี่ยนไฟล์รูปของไพ่: ลบข้อมูลรูปนี้ → แก้ path ที่หน้า “ไพ่” → เพิ่มข้อมูลรูปใหม่</Notice>}
      reload={reload}
    />
  );
}

export default function CardArtPage() {
  return (
    <>
      <PageTitle note="ข้อมูลของไฟล์รูปที่หน้าเว็บใช้จองพื้นที่ภาพ (ยังอัปโหลดรูปจากที่นี่ไม่ได้)">ข้อมูลรูปไพ่</PageTitle>
      <Suspense fallback={<p className="muted">กำลังโหลด…</p>}>
        <CardArtEditor />
      </Suspense>
    </>
  );
}
