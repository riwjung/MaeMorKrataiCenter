'use client';

import { useEffect, useRef, useState } from 'react';
import { useAuth } from '@/components/auth.tsx';
import { ErrorBox, useLoad } from '@/components/ui.tsx';
import { API_URL } from '@/lib/config.ts';
import { openLibrary, type Library } from '@/lib/practice-store.ts';
import {
  backup,
  categories,
  draw,
  million,
  practice,
  prompts,
  restore,
  steps,
  type Practice,
} from '@/lib/practice.ts';
import { Art, type Deck } from './deck';
import { Editor } from './editor';
import s from './room.module.css';

function download(rows: Practice[]) {
  const blob = new Blob([backup(rows)], { type: 'application/json' });
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = 'mmk-practice-' + Date.now() + '.json';
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 60000);
}
export default function PracticePage() {
  const { admin, me } = useAuth();
  const { data, error, reload } = useLoad(() => admin.cards.list());
  if (error) return <ErrorBox error={error} onRetry={reload} />;
  if (!data || !me?.id) return <p>กำลังเปิดห้องฝึก…</p>;
  const deck = new Map(data.map((c) => [c.id, c]));
  return <Room key={me.id} scope={API_URL + '/' + me.id} deck={deck} />;
}

function Room({ scope, deck }: { scope: string; deck: Deck }) {
  const [db, ready] = useState<Library>();
  const [rows, list] = useState<Practice[]>([]);
  const [draft, edit] = useState<Practice>();
  const [error, fail] = useState(false);
  const [busy, loading] = useState(false);
  const [status, report] = useState('');
  const [filter, filterBy] = useState('ทั้งหมด');
  const [q, search] = useState('');
  const serial = useRef(0);
  const file = useRef<HTMLInputElement>(null);
  useEffect(() => {
    let active = true,
      library: Library | undefined;
    openLibrary(scope)
      .then(async (l) => {
        if (!active) {
          l.close();
          return;
        }
        library = l;
        const data = await l.all();
        if (active) {
          list(data);
          ready(l);
        }
      })
      .catch(() => {
        if (active) fail(true);
      });
    return () => {
      active = false;
      library?.close();
    };
  }, [scope]);
  const ids = [...deck.keys()];
  const count = rows.filter((p) => p.complete).length;
  const canExample = million.every((id) => deck.has(id));
  const matches = rows.filter(
    (p) => (filter === 'ทั้งหมด' || p.complete === (filter === 'ต้นแบบ')) && p.question.includes(q.trim()),
  );
  function save(next: Practice) {
    if (!db || error) return;
    const ticket = ++serial.current;
    const row = { ...next, updated: Date.now() };
    edit({ ...row, revision: row.revision + 1 });
    report('กำลังบันทึก…');
    db.write([row], 'save')
      .then(() => {
        if (ticket === serial.current) report('บันทึกในเครื่องแล้ว ✓');
      })
      .catch(() => fail(true));
  }
  function start(p: Practice) {
    save(p);
    window.scrollTo(0, 0);
  }
  async function refresh(change?: () => Promise<string>) {
    if (!db || busy) return;
    ++serial.current;
    loading(true);
    try {
      const message = await change?.();
      list(await db.all());
      edit(undefined);
      report(message ?? '');
      filterBy('ทั้งหมด');
      search('');
      window.scrollTo(0, 0);
    } catch {
      fail(true);
    } finally {
      loading(false);
    }
  }
  async function importFile(f: File) {
    if (!db) return;
    let incoming: Practice[];
    try {
      incoming = restore(await f.text(), ids);
    } catch {
      report('นำเข้าไม่ได้ กรุณาใช้ไฟล์สำรองจากห้องฝึกที่มีไพ่ตรงกับสำรับนี้');
      return;
    }
    await refresh(async () => {
      const added = await db.write(incoming, 'import');
      return 'เพิ่ม ' + added + ' งาน · ข้ามงานซ้ำ ' + (incoming.length - added) + ' งาน';
    });
  }
  if (error)
    return (
      <div role="alert" className="error">
        บันทึกในเครื่องไม่ได้ หรือมีการแก้ไขจากแท็บอื่น กรุณาสำรองงานก่อนโหลดใหม่
        {draft && (
          <button onClick={() => download([{ ...draft, id: crypto.randomUUID() }])}>
            สำรองงานนี้เป็นสำเนา
          </button>
        )}
        <button onClick={() => location.reload()}>โหลดใหม่</button>
      </div>
    );
  if (!db) return <p>กำลังเปิดสมุดฝึก…</p>;
  return (
    <div className={s.room}>
      {draft ? (
        <Editor
          key={draft.id}
          p={draft}
          deck={deck}
          save={save}
          back={() => void refresh()}
          status={status}
        />
      ) : (
        <>
          <section className={s.hero}>
            <div className={s.fan} aria-hidden="true">
              {(canExample ? million : ids.slice(0, 4)).map((id) => (
                <Art key={id} deck={deck} id={id} />
              ))}
            </div>
            <div>
              <small>สมุดฝึกอ่านไพ่ • 3 + 1</small>
              <h1>ห้องฝึกแม่หมอ</h1>
              <p>อ่านจากภาพ ให้คะแนน แล้วเล่าด้วยคำของเรา</p>
              {canExample && (
                <button onClick={() => start(practice(million, 0, prompts[0]![0]!))}>
                  ลองโจทย์ “จะได้เงินล้านไหม” →
                </button>
              )}
              <button disabled={ids.length < 4} onClick={() => start(practice(draw(ids), 0, ''))}>
                + ตั้งคำถามเองและสุ่มไพ่
              </button>
              {ids.length < 4 && <p>ต้องมีไพ่อย่างน้อย 4 ใบจึงจะเริ่มได้</p>}
            </div>
          </section>
          <small>
            ใช้คำถามสมมติเท่านั้น · เก็บในเบราว์เซอร์นี้แยกตามบัญชี ไม่มีการเผยแพร่หรือส่งไปฝึก AI
          </small>
          <section className={s.panel}>
            <div className={s.bar}>
              <h2>สมุดของฉัน</h2>
              <strong className={s.tag}>
                ต้นแบบ {count} · ร่าง {rows.length - count}
              </strong>
            </div>
            <div className={s.stats}>
              {categories.map((cat, i) => (
                <div key={cat}>
                  <strong>{rows.filter((r) => r.complete && r.category === i).length}</strong>
                  <small>{cat}</small>
                </div>
              ))}
            </div>
            {status && (
              <p className="notice" role="status">
                {status}
              </p>
            )}
            {rows.length > 0 ? (
              <>
                <div className={s.row}>
                  {['ทั้งหมด', 'ร่าง', 'ต้นแบบ'].map((x) => (
                    <button key={x} aria-pressed={filter === x} onClick={() => filterBy(x)}>
                      {x}
                    </button>
                  ))}
                </div>
                <input
                  type="search"
                  placeholder="ค้นหาจากคำถาม"
                  aria-label="ค้นหางาน"
                  value={q}
                  onChange={(e) => search(e.target.value)}
                />
                {matches.map((p) => (
                  <div key={p.id} className={s.item}>
                    <button
                      disabled={busy}
                      onClick={() => {
                        edit(p);
                        report('บันทึกในเครื่องแล้ว ✓');
                        window.scrollTo(0, 0);
                      }}
                    >
                      <small>
                        {categories[p.category]} · {new Date(p.updated).toLocaleDateString('th-TH')}
                      </small>
                      <strong>{p.question || 'ยังไม่ได้ตั้งคำถาม'}</strong>
                      {p.complete ? 'ดูต้นแบบ · ' + p.total + '/100 →' : 'ทำต่อ · ' + steps[p.step] + ' →'}
                    </button>
                    <button
                      disabled={busy}
                      className="danger"
                      onClick={() => {
                        if (
                          confirm(
                            'ลบงาน “' + (p.question || 'ยังไม่ได้ตั้งคำถาม') + '” ออกจากเครื่องนี้หรือไม่?',
                          )
                        )
                          void refresh(async () => {
                            await db.write([p], 'delete');
                            return 'ลบแล้ว';
                          });
                      }}
                    >
                      ลบ
                    </button>
                  </div>
                ))}
                {!matches.length && <small>ไม่พบงานที่ตรงกัน</small>}
              </>
            ) : (
              <small>เริ่มฝึกด้านบน แล้วกลับมาทำร่างต่อได้ที่นี่</small>
            )}
          </section>
          <section className={s.panel}>
            <h2>สำรองและย้ายเครื่อง</h2>
            <small>
              ล้างข้อมูลเว็บแล้วงานจะหาย เก็บไฟล์ไว้ในที่ส่วนตัว เมื่อนำเข้าจะข้ามงานที่มีรหัสเดิม
            </small>
            <div className={s.row}>
              <button disabled={!rows.length || busy} onClick={() => download(rows)}>
                สำรองทั้งหมด
              </button>
              <button className="ghost" disabled={busy} onClick={() => file.current?.click()}>
                นำเข้าไฟล์
              </button>
              <input
                hidden
                ref={file}
                type="file"
                accept=".json,application/json"
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  e.target.value = '';
                  if (f) void importFile(f);
                }}
              />
            </div>
          </section>
        </>
      )}
    </div>
  );
}
