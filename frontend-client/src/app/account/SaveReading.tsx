'use client';
import { useState } from 'react';
import { accounts, failure, providerName, type Member } from '../../lib/member-api';
import { useSession } from './useSession';
import s from './account.module.css';

export default function SaveReading({ id, proof }: { id: string; proof: string }) {
  const { session, error, refresh } = useSession();
  const [saved, setSaved] = useState('');
  if (error)
    return (
      <div className={s.save}>
        <span>ยังเชื่อมต่อสมุดคำทำนายไม่ได้</span>
        <button onClick={refresh}>ลองเชื่อมต่อใหม่</button>
      </div>
    );
  if (!session) return <p role="status">กำลังตรวจสอบบัญชี…</p>;
  if (!session.member)
    return (
      <div className={s.save}>
        <strong>อยากเก็บคำทำนายนี้ไว้อ่านอีกครั้งไหม</strong>
        {session.providers.length ? (
          <>
            <p>เข้าสู่ระบบในแท็บใหม่ แล้วกลับมาที่หน้านี้เพื่อกดบันทึก</p>
            <a href="/account/" target="_blank" rel="noopener noreferrer">
              เข้าสู่ระบบ ↗
            </a>
            <button onClick={refresh}>ตรวจสอบบัญชีอีกครั้ง</button>
          </>
        ) : (
          <p>ยังไม่เปิดรับสมาชิก คุณยังอ่านผลในหน้านี้ได้ตามปกติ</p>
        )}
      </div>
    );
  return (
    <SaveButton
      key={session.member.id}
      member={session.member}
      saved={saved === session.member.id}
      save={async () => {
        await accounts.save(id, proof, session.member!.id);
        setSaved(session.member!.id);
      }}
      refresh={refresh}
    />
  );
}
function SaveButton({
  member,
  saved,
  save,
  refresh,
}: {
  member: Member;
  saved: boolean;
  save: () => Promise<void>;
  refresh: () => void;
}) {
  const [error, report] = useState('');
  const [busy, setBusy] = useState(false);
  async function submit() {
    if (busy) return;
    setBusy(true);
    report('');
    try {
      await save();
    } catch (e) {
      const problem = failure(e);
      report(problem.message);
      if ([401, 403].includes(problem.status)) refresh();
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className={s.save}>
      <strong>
        {member.display_name} · {providerName[member.provider]}
      </strong>
      {saved ? (
        <>
          <p role="status">บันทึกในสมุดคำทำนายแล้ว</p>
          <a href="/account/" target="_blank" rel="noopener noreferrer">
            เปิดสมุดคำทำนาย ↗
          </a>
        </>
      ) : (
        <>
          <p>
            เก็บไพ่และคำอ่าน 30 วันนับจากเปิดไพ่ รวมใบที่สี่เมื่อเปิดแล้ว
            โดยไม่เก็บคำถามที่พิมพ์หรือข้อคิดเฉพาะในแท็บนี้
          </p>
          <button disabled={busy} onClick={submit}>
            {busy ? 'กำลังบันทึก…' : 'บันทึกในสมุดคำทำนาย'}
          </button>
        </>
      )}
      {error && <p role="alert">{error}</p>}
    </div>
  );
}
