'use client';

import Link from 'next/link';
import { useRef } from 'react';
import { useSearchParams } from 'next/navigation';
import { useAuth } from '@/components/auth.tsx';
import { ErrorBox, PageTitle, useLoad } from '@/components/ui.tsx';
import { ApiError } from '@/lib/errors.ts';
import type { Category, Intent, Stage } from '@/lib/readings-api.ts';

const PATH = '/readings/';
const categories: Record<Category, string> = { love: 'ความรัก', work: 'การงาน', money: 'การเงิน', life: 'ชีวิต' };
const intents: Record<Intent, string> = {
  direction: 'ทิศทาง', clarify: 'ขอความชัดเจน', commitment: 'ความจริงจัง', breakup: 'การเลิกรา',
  reconcile: 'การคืนดี', contact: 'การติดต่อ', feelings: 'ความรู้สึก', outcome: 'ผลลัพธ์',
};
const positions = { past: 'อดีต', present: 'ปัจจุบัน', future: 'อนาคต', expansion: 'ไพ่ขยาย' };
const date = new Intl.DateTimeFormat('th-TH', { dateStyle: 'short', timeStyle: 'short', timeZone: 'Asia/Bangkok' });

function listQuery(filtered: boolean, cursor: string | null = null) {
  const query = new URLSearchParams();
  if (filtered) query.set('needs_owner', 'true');
  if (cursor) query.set('cursor', cursor);
  return query;
}

function url(query: URLSearchParams) {
  return query.size ? PATH + '?' + query : PATH;
}

export function OwnerReadings() {
  const { me } = useAuth();
  const params = useSearchParams();
  if (me?.role !== 'owner') return <p role="alert">เฉพาะเจ้าของเท่านั้นที่ดูที่มาคำทำนายได้</p>;
  const filtered = params.get('needs_owner') === 'true';
  const cursor = params.get('cursor');
  const id = params.get('id');
  if (id !== null) {
    const back = url(listQuery(filtered, cursor));
    return <>
      <Link href={back}>กลับไปรายการคำทำนาย</Link>
      {/^[A-Za-z0-9_-]{22}$/.test(id) ? <Trace key={id} id={id} /> : <p role="alert">ไม่พบคำทำนายนี้</p>}
    </>;
  }
  return <ReadingList key={JSON.stringify([filtered, cursor])} filtered={filtered} cursor={cursor} />;
}

function ReadingList({ filtered, cursor }: { filtered: boolean; cursor: string | null }) {
  const { admin } = useAuth();
  const { data, error, reload } = useLoad(() => admin.readings.list(filtered, cursor));
  const current = listQuery(filtered, cursor);
  return <>
    <PageTitle>ที่มาคำทำนาย</PageTitle>
    <nav className="tabs" aria-label="กรองรายการคำทำนาย">
      <Link href={PATH} aria-current={!filtered ? 'page' : undefined}>ทั้งหมด</Link>
      <Link href={url(listQuery(true))} aria-current={filtered ? 'page' : undefined}>เฉพาะที่รอเจ้าของตรวจ</Link>
    </nav>
    {error ? <ErrorBox error={error} onRetry={() => void reload()} /> : !data ? <p>กำลังโหลด…</p> :
      data.readings.length === 0 ? <p>ยังไม่มีคำทำนายในรายการนี้</p> :
      <div className="list table-wrap"><table className="knowledge-table"><thead><tr>
        <th>รหัสคำทำนาย</th><th>เวลาเปิดไพ่ (ไทย)</th><th>ตำรา</th><th>หมวด / คำถาม</th><th>ไพ่ขยาย</th><th>ผลการอ่าน</th>
      </tr></thead><tbody>{data.readings.map((row) => {
        const detail = new URLSearchParams(current);
        detail.set('id', row.reading_id);
        return <tr key={row.reading_id}>
          <td><Link prefetch={false} href={url(detail)}>{row.reading_id}</Link></td>
          <td>{date.format(row.started_at * 1000)}</td><td>{row.release_id}</td>
          <td>{categories[row.category]} / {intents[row.question_type]}</td>
          <td>{row.fourth_card_drawn ? 'เปิดแล้ว' : 'ยังไม่เปิด'}</td>
          <td>{row.needs_owner ? 'รอเจ้าของตรวจ' : 'พร้อม'}</td>
        </tr>;
      })}</tbody></table></div>}
    <nav className="actions" aria-label="หน้ารายการคำทำนาย">
      {cursor && <Link href={url(listQuery(filtered))}>กลับหน้าแรก</Link>}
      {!error && data?.next_cursor && <Link href={url(listQuery(filtered, data.next_cursor))}>หน้าถัดไป</Link>}
    </nav>
  </>;
}

function Trace({ id }: { id: string }) {
  const { admin } = useAuth();
  // Opening a trace is audited. Share the request if React replays the mount effect.
  const request = useRef<ReturnType<typeof admin.readings.trace> | null>(null);
  const { data, error, reload } = useLoad(() => {
    request.current ??= admin.readings.trace(id).catch(problem => {
      request.current = null;
      throw problem;
    });
    return request.current;
  });
  if (error instanceof ApiError && error.status === 404) return <p role="alert">ไม่พบคำทำนายนี้</p>;
  if (error) return <ErrorBox error={error} onRetry={() => void reload()} />;
  if (!data) return <p>กำลังโหลดที่มาคำทำนาย…</p>;
  return <>
    <PageTitle note={data.reading_id}>ที่มาคำทำนายรายครั้ง</PageTitle>
    <section className="knowledge-card">
      <p>ตำราที่ใช้ · <Link href={'/knowledge-releases/?id=' + encodeURIComponent(data.release_id)}>{data.release_id}</Link></p>
      <p>{categories[data.selection.category]} · {intents[data.selection.question_type]}
        {data.selection.relationship_status && ' · รหัสสถานะความสัมพันธ์ ' + data.selection.relationship_status}</p>
      <h2>ไพ่ที่เปิด</h2>
      <ol>{data.cards.map(card => <li key={card.position}>{positions[card.position]} · {card.display_name} <code>{card.card_key}</code></li>)}</ol>
    </section>
    {data.stages.map(stage => <StageView key={stage.stage} stage={stage} />)}
  </>;
}

function StageView({ stage }: { stage: Stage }) {
  const { result, trace } = stage;
  const { weights, verdict } = trace;
  return <section className="knowledge-card">
    <h2>{stage.stage === 1 ? 'คำทำนายจากไพ่สามใบ' : 'คำทำนายจากไพ่ขยาย'}</h2>
    <p>{result.state === 'ready' ? 'พร้อม' : 'รอเจ้าของตรวจ'}</p>
    {result.blocks?.map((block, i) => <p className="trace-text" key={i}>{block}</p>)}
    <h3>ที่มาของผลอ่าน</h3>
    <dl className="trace-values">
      <dt>แถวตำราที่ใช้</dt><dd>{trace.row_keys.length ? trace.row_keys.map(key => <div key={key}><code>{key}</code></div>) : '—'}</dd>
      <dt>คะแนนไพ่ตามลำดับ</dt><dd>{trace.scores.join(', ') || '—'}</dd>
      {trace.role && <><dt>บทบาทไพ่ขยาย</dt><dd>{trace.role}</dd></>}
      {stage.advice_target && <><dt>ตำแหน่งที่ได้รับคำแนะนำ</dt><dd>{positions[stage.advice_target]}</dd></>}
      {weights && <><dt>น้ำหนักตามลำดับ</dt><dd>{weights.numerators.join(', ')} (ตัวหาร {weights.denominator})</dd></>}
      {verdict && <>
        <dt>คะแนนรวม</dt><dd>{verdict.total_numerator}/{verdict.total_denominator} (ปัดแล้ว {(verdict.rounded_hundredths / 100).toFixed(2)})</dd>
        <dt>ระดับผลอ่าน</dt><dd>{verdict.level}</dd>
        {verdict.level_before_turn !== null && <><dt>ระดับก่อนเปลี่ยนทิศทาง</dt><dd>{verdict.level_before_turn}</dd></>}
      </>}
    </dl>
    {trace.diagnostics.length > 0 && <><h3>รายการที่ต้องตรวจ</h3><ul>{trace.diagnostics.map((issue, i) =>
      <li key={i}><code>{issue.record}</code> · ช่อง <code>{issue.field}</code></li>)}</ul></>}
  </section>;
}
