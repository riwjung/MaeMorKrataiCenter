'use client';

import { useState } from 'react';
import { useAuth } from '@/components/auth.tsx';
import { ErrorBox, PageTitle, useLoad } from '@/components/ui.tsx';
import type { AiQuota } from '@/lib/readings-api.ts';
import styles from './quota.module.css';

const number = new Intl.NumberFormat('th-TH').format;
const time = new Intl.DateTimeFormat('th-TH', {
  dateStyle: 'medium', timeStyle: 'medium', timeZone: 'Asia/Bangkok',
});
const modes = { typed: 'เปิดโหมดพิมพ์เอง', predefined_only: 'เฉพาะคำถามแนะนำ', closed: 'ปิดรับคำถาม' };

export default function QuotaPage() {
  const { me } = useAuth();
  if (me?.role !== 'owner') return <p role="alert">เฉพาะเจ้าของเท่านั้นที่ดูโควตา AI ได้</p>;
  return <OwnerQuota />;
}

function OwnerQuota() {
  const { admin } = useAuth();
  const { data, error, reload } = useLoad(admin.readings.quota);
  const [busy, setBusy] = useState(false);
  async function refresh() {
    setBusy(true);
    try { await reload(); } finally { setBusy(false); }
  }

  return <>
    <PageTitle note="งบตรวจคำถามด้วย Clef ที่แอปกำหนดไว้ ยอดนี้ไม่รวมการใช้งานอื่นในบัญชี Cloudflare">โควตา AI</PageTitle>
    <div className="panel-head">
      <span className="muted" role="status">
        {busy || (!error && !data) ? 'กำลังโหลด…' : error ? 'โหลดข้อมูลไม่สำเร็จ'
          : data && 'ข้อมูล ณ ' + time.format(data.as_of * 1000) + ' น. (เวลาไทย)'}
      </span>
      <button className="ghost" disabled={busy || (!data && !error)} onClick={refresh}>รีเฟรช</button>
    </div>
    {error ? <ErrorBox error={error} /> : data && <Summary q={data} />}
  </>;
}

function Summary({ q }: { q: AiQuota }) {
  const rows = [
    ['ยืนยันยอดใช้วันนี้', q.settled_today, 'var(--accent)'],
    ['จองวันนี้ รอสรุปยอด', q.pending_today, '#eab54c'],
    ['จองค้างจากวันก่อน', q.carried, '#bc642c'],
    ['คงเหลือ', q.remaining, '#dfdce8'],
  ] as const;
  const short = q.mode !== 'closed' && q.per_call !== null && q.remaining < q.per_call;

  return <div className={styles.summary}>
    <section className="knowledge-card">
      <h2>จองเพิ่มได้อีก <strong>{number(q.calls_available)}</strong> ครั้ง</h2>
      <p>เหลือ {number(q.remaining)} จาก {number(q.limit)} Neurons
        {q.per_call !== null && ' · ต้องจองครั้งละ ' + number(q.per_call) + ' Neurons'}</p>
      {short && <p className={styles.warning}>ขาดอีก {number(q.per_call! - q.remaining)} Neurons จึงจะตรวจคำถามเพิ่มได้</p>}
      {q.carried > 0 && <p>เวลา 07:05 น. ระบบจะคืนยอดค้าง {number(q.carried)} Neurons จากเมื่อวาน กดรีเฟรชเพื่อดูยอดใหม่</p>}
      <svg viewBox={"0 0 " + q.limit + " 12"} preserveAspectRatio="none" aria-hidden="true">
        {rows.map(([label, value, color], i) =>
          <rect key={label} x={rows.slice(0, i).reduce((sum, row) => sum + row[1], 0)}
            width={value} height="12" fill={color} />)}
      </svg>
      <dl>
        {rows.map(([label, value, color]) => <div key={label}>
          <dt><svg width="10" height="10" aria-hidden="true"><circle cx="5" cy="5" r="5" fill={color} /></svg>{label}</dt>
          <dd>{number(value)}</dd>
        </div>)}
      </dl>
    </section>
    <section className="knowledge-card">
      <h2>การนับโควตา</h2>
      <p>ยืนยันยอดวันนี้ {number(q.settled_count)} ครั้ง · รอสรุปยอดรวม {number(q.pending_count)} ครั้ง</p>
      <p>เริ่มนับวันใหม่เวลา 07:00 น. ตามเวลาไทย ระบบกันยอดจองค้างจากเมื่อวานถึง 07:05 น. แล้วคืนวงเงินให้อัตโนมัติ</p>
      {!q.verified_usage && q.per_call !== null && <p>ระหว่างวันยังกันเต็มจำนวนต่อครั้ง เพราะยังยืนยันยอดที่ Cloudflare คิดจริงไม่ได้</p>}
      <p className="muted">นโยบาย {q.policy ?? 'ยังไม่มี'} · {modes[q.mode]}</p>
    </section>
  </div>;
}
