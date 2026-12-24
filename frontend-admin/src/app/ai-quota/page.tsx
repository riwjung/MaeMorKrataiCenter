'use client';

import { useState } from 'react';
import { useAuth } from '@/components/auth.tsx';
import { ErrorBox, PageTitle, useLoad } from '@/components/ui.tsx';
import type { AiQuota, SummaryQuota } from '@/lib/readings-api.ts';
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
    <PageTitle note="งบตรวจคำถามด้วย Clef และงบสรุปคำตอบที่แอปกำหนดไว้ ยอดนี้ไม่รวมการใช้งานอื่นในบัญชี Cloudflare">โควตา AI</PageTitle>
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

type Ledger = Pick<SummaryQuota, 'limit' | 'settled_today' | 'pending_today' | 'carried' | 'remaining'>;

function Bar({ q }: { q: Ledger }) {
  const rows = [
    ['ยืนยันยอดใช้วันนี้', q.settled_today, 'var(--accent)'],
    ['จองวันนี้ รอสรุปยอด', q.pending_today, '#eab54c'],
    ['จองค้างจากวันก่อน', q.carried, '#bc642c'],
    ['คงเหลือ', q.remaining, '#dfdce8'],
  ] as const;
  return <>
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
  </>;
}

function Summary({ q }: { q: AiQuota }) {
  const short = q.mode !== 'closed' && q.per_call !== null && q.remaining < q.per_call;

  return <div className={styles.summary}>
    <section className="knowledge-card" aria-labelledby="clef-budget">
      <p className={styles.eyebrow}>ตรวจคำถาม (Clef)</p>
      <h2 id="clef-budget">จองเพิ่มได้อีก <strong>{number(q.calls_available)}</strong> ครั้ง</h2>
      <p>เหลือ {number(q.remaining)} จาก {number(q.limit)} Neurons
        {q.per_call !== null && ' · ต้องจองครั้งละ ' + number(q.per_call) + ' Neurons'}</p>
      {short && <p className={styles.warning}>ขาดอีก {number(q.per_call! - q.remaining)} Neurons จึงจะตรวจคำถามเพิ่มได้</p>}
      {q.carried > 0 && <p>เวลา 07:05 น. ระบบจะคืนยอดค้าง {number(q.carried)} Neurons จากเมื่อวาน กดรีเฟรชเพื่อดูยอดใหม่</p>}
      <Bar q={q} />
    </section>
    {q.summary && <SummaryBudget s={q.summary} typed={q.mode === 'typed'} />}
    <section className="knowledge-card">
      <h2>การนับโควตา</h2>
      <p>ตรวจคำถาม: ยืนยันยอดวันนี้ {number(q.settled_count)} ครั้ง · รอสรุปยอดรวม {number(q.pending_count)} ครั้ง</p>
      {q.summary && <p>สรุปคำตอบ: ยืนยันยอดวันนี้ {number(q.summary.settled_count)} ครั้ง · รอสรุปยอดรวม {number(q.summary.pending_count)} ครั้ง</p>}
      <p>เริ่มนับวันใหม่เวลา 07:00 น. ตามเวลาไทย ระบบกันยอดจองค้างจากเมื่อวานถึง 07:05 น. แล้วคืนวงเงินให้อัตโนมัติ</p>
      {!q.verified_usage && q.per_call !== null && <p>ตรวจคำถามยังกันเต็มจำนวนต่อครั้งตลอดวัน เพราะยังยืนยันยอดที่ Cloudflare คิดจริงไม่ได้</p>}
      <p className="muted">นโยบาย {q.policy ?? 'ยังไม่มี'} · {modes[q.mode]}</p>
    </section>
  </div>;
}

function SummaryBudget({ s, typed }: { s: SummaryQuota; typed: boolean }) {
  const short = typed && s.remaining < s.per_call;
  return <section className="knowledge-card" aria-labelledby="summary-budget">
    <p className={styles.eyebrow}>สรุปคำตอบด้วย AI</p>
    <h2 id="summary-budget">สรุปเพิ่มได้อีก <strong>{number(s.calls_available)}</strong> ครั้ง</h2>
    <p>เหลือ {number(s.remaining)} จาก {number(s.limit)} Neurons · กันไว้ครั้งละ {number(s.per_call)} Neurons
      แล้วปรับเป็นยอดที่ Cloudflare แจ้งเมื่อสรุปเสร็จ</p>
    {!typed && <p className={styles.warning}>สรุปได้เฉพาะคำถามที่พิมพ์เอง โหมดตอนนี้จึงยังสรุปไม่ได้</p>}
    {short && <p className={styles.warning}>ขาดอีก {number(s.per_call - s.remaining)} Neurons จึงจะสรุปเพิ่มได้</p>}
    {s.carried > 0 && <p>เวลา 07:05 น. ระบบจะคืนยอดค้าง {number(s.carried)} Neurons จากเมื่อวาน</p>}
    <Bar q={s} />
    <p className="muted">หน้านี้นับจากยอดจองในฐานข้อมูล ไม่ได้บอกว่าเปิดฟีเจอร์สรุปอยู่หรือไม่</p>
  </section>;
}
