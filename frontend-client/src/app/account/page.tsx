'use client';

import Link from 'next/link';
import { useEffect, useRef, useState } from 'react';
import { accounts, failure, providerName, type Item, type Member, type Session } from '../../lib/member-api';
import { categoryLabel, intentLabel, positionLabel, type Saved, type StageText } from '../../lib/reading-api';
import { useMasterData } from '../../lib/master-data';
import { notifyLogout, useSession } from './useSession';
import s from './account.module.css';

const date = (seconds: number) =>
  new Date(seconds * 1000).toLocaleDateString('th-TH', { day: 'numeric', month: 'short', year: 'numeric' });
export default function Account() {
  const { session, error, refresh } = useSession();
  return (
    <main className={s.page}>
      <header>
        <Link href="/">← แม่หมอกระต่าย</Link>
        <Link href="/reading/">เปิดไพ่ 3+1 →</Link>
      </header>
      <section className={s.content}>
        <small className={s.kicker}>☾　ห้องไพ่ใต้แสงจันทร์</small>
        <h1>สมุดคำทำนาย</h1>
        {error ? (
          <div role="alert">
            <p>{error}</p>
            <button onClick={refresh}>ลองใหม่</button>
          </div>
        ) : !session ? (
          <p role="status">กำลังเปิดสมุด…</p>
        ) : session.member ? (
          <Shelf key={session.member.id} member={session.member} refresh={refresh} />
        ) : (
          <SignIn session={session} />
        )}
      </section>
    </main>
  );
}

function SignIn({ session }: { session: Session }) {
  const failed = new URLSearchParams(location.search).get('login') === 'failed';
  return (
    <div className={s.login}>
      <div className={s.moon} aria-hidden="true">
        ✦ ☽ ✦
      </div>
      <h2>กลับมาอ่านไพ่ของคุณได้ทุกที่</h2>
      <p>เลือกบันทึกหลังเปิดไพ่ แล้วกลับมาอ่านได้ภายใน 30 วันนับจากวันที่เปิดไพ่</p>
      {failed && <p role="alert">ยังเข้าสู่ระบบไม่สำเร็จ กรุณาลองอีกครั้ง</p>}
      {session.providers.length ? (
        <>
          {session.providers.map((provider) => (
            <form key={provider} method="post" action={'/v1/member/login/' + provider}>
              <button className={provider === 'line' ? s.line : s.google}>
                เข้าสู่ระบบด้วย {providerName[provider]}
              </button>
            </form>
          ))}
          <small>ครั้งแรกระบบจะสร้างบัญชีให้ ใช้วิธีเดิมทุกครั้ง เพราะ LINE และ Google แยกสมุดกัน</small>
        </>
      ) : (
        <p>ระบบสมาชิกยังไม่เปิดให้บริการ</p>
      )}
      <Link href="/reading/">เปิดไพ่แบบผู้เยี่ยมชม →</Link>
    </div>
  );
}

function Shelf({ member, refresh }: { member: Member; refresh: () => void }) {
  const [rows, list] = useState<Item[]>([]);
  const [cursor, more] = useState<string | null>(null);
  const [detail, show] = useState<Saved>();
  const [busy, setBusy] = useState(true);
  const [loaded, ready] = useState(false);
  const [message, note] = useState('');
  const [error, report] = useState('');
  const dialog = useRef<HTMLDialogElement>(null);
  const ticket = useRef(0);
  async function run(task: () => Promise<() => void>) {
    const id = ++ticket.current;
    setBusy(true);
    report('');
    note('');
    try {
      const apply = await task();
      if (ticket.current === id) apply();
    } catch (e) {
      if (ticket.current !== id) return;
      const problem = failure(e);
      if (problem.status === 401 || problem.status === 403) {
        show(undefined);
        list([]);
        refresh();
      } else report(problem.message);
    } finally {
      if (ticket.current === id) setBusy(false);
    }
  }
  function load(after?: string) {
    return run(async () => {
      const result = await accounts.list(after);
      return () => {
        list((prev) => (after ? [...prev, ...result.items] : result.items));
        more(result.next_cursor);
        ready(true);
      };
    });
  }
  useEffect(() => {
    void load();
    return () => {
      ticket.current++;
    };
  }, []);
  useEffect(() => {
    if (!rows.length) return;
    const cutoff = Math.min(...rows.map((i) => i.expires_at)) * 1000;
    const timer = setTimeout(
      () => {
        const now = Date.now() / 1000;
        list((current) => current.filter((r) => r.expires_at > now));
        show((old) => (old && old.expires_at <= now ? undefined : old));
      },
      Math.min(2147483000, Math.max(0, cutoff - Date.now() + 50)),
    );
    return () => clearTimeout(timer);
  }, [rows]);
  function logout() {
    return run(async () => {
      await accounts.logout();
      return () => {
        list([]);
        show(undefined);
        notifyLogout();
        refresh();
      };
    });
  }
  function remove(id: string) {
    return run(async () => {
      await accounts.remove(id);
      return () => {
        show(undefined);
        list((prev) => prev.filter((r) => r.id !== id));
        note('ลบผลอ่านแล้ว');
      };
    });
  }
  return (
    <>
      <div className={s.profile}>
        <div>
          <strong>{member.display_name}</strong>
          <small>เข้าสู่ระบบด้วย {providerName[member.provider]}</small>
        </div>
        <button disabled={busy} onClick={logout}>
          ออกจากระบบ
        </button>
      </div>
      {busy && <p role="status">กำลังดำเนินการ…</p>}
      {message && <p role="status">{message}</p>}
      {error && (
        <div role="alert">
          <p>{error}</p>
          <button
            onClick={() => {
              show(undefined);
              void load();
            }}
          >
            โหลดสมุดอีกครั้ง
          </button>
        </div>
      )}
      {detail ? (
        <>
          <button
            className={s.back}
            disabled={busy}
            onClick={() => {
              show(undefined);
              report('');
            }}
          >
            ← กลับไปดูประวัติ
          </button>
          <Result reading={detail} />
          <button className={s.danger} disabled={busy} onClick={() => dialog.current?.showModal()}>
            ลบผลอ่านนี้
          </button>
          <dialog ref={dialog} aria-label="ลบผลอ่าน">
            <h2>ลบผลอ่านนี้ถาวรไหม</h2>
            <p>เมื่อลบแล้วจะเปิดผลนี้จากอุปกรณ์ใดอีกไม่ได้</p>
            <form method="dialog">
              <button autoFocus>ยกเลิก</button>
              <button className={s.danger} onClick={() => void remove(detail.id)}>
                ยืนยันลบ
              </button>
            </form>
          </dialog>
        </>
      ) : (
        <>
          <p>ประวัติที่คุณเลือกบันทึก · เก็บไว้ 30 วันนับจากเปิดไพ่</p>
          {loaded && !rows.length && !cursor && (
            <div className={s.login}>
              <div className={s.moon} aria-hidden="true">
                ☽
              </div>
              <h2>ยังไม่มีคำทำนายที่บันทึกไว้</h2>
              <p>หลังอ่านผลไพ่ แตะ “บันทึกในสมุดคำทำนาย” เพื่อเก็บไว้อ่านทีหลัง</p>
              <Link href="/reading/">เริ่มเปิดไพ่ →</Link>
            </div>
          )}
          {rows.map((r) => (
            <button
              className={s.item}
              key={r.id}
              disabled={busy}
              onClick={() =>
                void run(async () => {
                  const result = await accounts.read(r.id);
                  return () => {
                    show(result);
                    window.scrollTo(0, 0);
                  };
                })
              }
            >
              <span>
                <small>
                  {date(r.started_at)} · {r.expanded ? 'ไพ่ 3+1 ใบ' : 'ไพ่ 3 ใบ'}
                </small>
                <strong>
                  {categoryLabel[r.category]} · {intentLabel[r.question_type]}
                </strong>
                <small>อ่านได้ถึง {date(r.expires_at)}</small>
              </span>
              <span aria-hidden="true">›</span>
            </button>
          ))}
          {cursor && (
            <button disabled={busy} onClick={() => void load(cursor)}>
              ดูรายการก่อนหน้า
            </button>
          )}
        </>
      )}
    </>
  );
}

function Text({ result }: { result: StageText }) {
  return (
    <>
      {result.status === 'needs_owner' && <p>คำอ่านส่วนนี้รอเจ้าของตำราตรวจสอบ</p>}
      {result.text_th.map((line, i) => (
        <p key={i}>{line}</p>
      ))}
    </>
  );
}
function Result({ reading: r }: { reading: Saved }) {
  const { cards } = useMasterData();
  const drawn = [...r.baseline.cards, ...(r.expansion ? [r.expansion.card] : [])];
  return (
    <article className={s.result}>
      <small>
        {date(r.started_at)} · {intentLabel[r.selection.question_type]}
      </small>
      <h2>{categoryLabel[r.selection.category]}</h2>
      <div className={s.cards}>
        {drawn.map((c) => {
          const src = cards.find((x) => x.id === c.card_key)?.art;
          return (
            <div key={c.position}>
              {src && <img src={src} alt={c.display_name} />}
              <strong>{positionLabel[c.position]}</strong>
              <small>{c.display_name}</small>
            </div>
          );
        })}
      </div>
      <h3>คำทำนายจากไพ่สามใบ</h3>
      <Text result={r.baseline.result} />
      {r.expansion && (
        <>
          <h3>ไพ่ขยาย · {r.expansion.card.display_name}</h3>
          <Text result={r.expansion.result} />
          {r.expansion.advice_target && <p>คำแนะนำสำหรับตำแหน่ง{positionLabel[r.expansion.advice_target]}</p>}
        </>
      )}
      <small>
        ตำรา {r.release_id} · อ่านได้ถึง {date(r.expires_at)}
      </small>
    </article>
  );
}
