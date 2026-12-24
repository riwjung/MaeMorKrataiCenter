'use client';

import Link from 'next/link';
import { useAuth } from '@/components/auth.tsx';
import { ErrorBox, PageTitle, useLoad } from '@/components/ui.tsx';

export default function OverviewPage() {
  const { admin } = useAuth();
  const { data, error, reload } = useLoad(async () => {
    const [cards, art, daily, config] = await Promise.all([
      admin.cards.list(),
      admin.cardArt.list(),
      admin.daily.get(),
      admin.readingConfig.get(),
    ]);
    return { cards, art, daily, config };
  });

  if (error) return <ErrorBox error={error} onRetry={() => void reload()} />;
  if (!data) return <p className="muted">กำลังโหลด…</p>;

  const missingDaily = data.daily.cards.filter((c) => (c.missing_fields ?? []).length > 0).length;
  const tiles = [
    { href: '/cards/', label: 'ไพ่', value: data.cards.length, note: `${data.cards.filter((c) => c.art === null).length} ใบยังไม่มีรูป` },
    { href: '/card-art/', label: 'ข้อมูลรูปไพ่', value: data.art.cards.length, note: 'ขนาด, sha256, ขนาดไฟล์' },
    { href: '/daily/', label: 'ไพ่รายวัน', value: data.daily.cards.length, note: `${missingDaily} ใบยังขาดข้อความความรัก` },
    { href: '/reading-config/?tab=categories', label: 'หมวด', value: data.config.categories.length },
    { href: '/reading-config/?tab=situations', label: 'สถานการณ์', value: data.config.situations.length },
    { href: '/reading-config/?tab=suggestions', label: 'คำถามแนะนำ', value: data.config.suggestions.length },
    { href: '/reading-config/?tab=positions', label: 'ตำแหน่งไพ่', value: data.config.positions.length },
    { href: '/reading-config/?tab=love_statuses', label: 'สถานะความรัก', value: data.config.love_statuses.length },
  ];

  return (
    <>
      <PageTitle note="การแก้ไขจะไปถึงหน้าเว็บลูกค้าภายในประมาณ 10 นาที (D05)">ภาพรวมข้อมูลไพ่</PageTitle>
      <Link className="practice-entry" href="/practice/">ห้องฝึกแม่หมอ · อ่านไพ่ 3+1 และให้คะแนน →</Link>
      <div className="tiles">
        {tiles.map((t) => (
          <Link key={t.label} href={t.href} className="tile">
            <div className="tile-value">{t.value}</div>
            <div className="tile-label">{t.label}</div>
            {t.note ? <div className="muted small">{t.note}</div> : null}
          </Link>
        ))}
      </div>
      <p className="muted small">
        ไพ่รายวัน: version <code>{data.daily.version}</code> · อัปเดต {data.daily.updated} · สถานะ {data.daily.status}
      </p>
    </>
  );
}
