import { useRef, useState } from 'react';
import {
  cardNote,
  categories,
  dimensions,
  draw,
  level,
  missing,
  positions,
  prompts,
  reviews,
  steps,
  type Practice,
  type Score,
} from '@/lib/practice.ts';
import { Art, name, Picker, Spread, type Deck } from './deck';
import s from './room.module.css';

function Meter({
  title,
  hint,
  value,
  set,
  risk = false,
}: {
  title: string;
  hint: string;
  value: Score;
  set: (v: Score) => void;
  risk?: boolean;
}) {
  return (
    <div className={risk ? s.risk : s.meter}>
      <div className={s.bar}>
        <div>
          <strong>{title}</strong>
          <small>{hint}</small>
        </div>
        <input
          type="number"
          aria-label={title}
          inputMode="numeric"
          placeholder="–"
          min={0}
          max={100}
          value={value ?? ''}
          onChange={(e) => {
            const n = e.target.valueAsNumber;
            set(Number.isFinite(n) ? Math.max(0, Math.min(100, Math.round(n))) : null);
          }}
        />
      </div>
      <input
        type="range"
        aria-label={'เลื่อนคะแนน' + title}
        aria-valuetext={value === null ? 'ยังไม่ได้ให้คะแนน' : value + ' จาก 100'}
        min={0}
        max={100}
        value={value ?? 50}
        onChange={(e) => set(+e.target.value)}
        onPointerUp={(e) => {
          if (value === null) set(+e.currentTarget.value);
        }}
      />
    </div>
  );
}

function Notes({ p, deck }: { p: Practice; deck: Deck }) {
  return (
    <>
      {p.cards.map((c, i) => (
        <div key={c.id} className={s.note}>
          <strong>
            {positions[i]} · {name(deck, c.id)} {c.score !== null && ' · ' + c.score + '/100'}
          </strong>
          {c.symbol && <small>{c.symbol}</small>}
          <div>{c.meaning || 'ยังไม่ได้เขียน'}</div>
        </div>
      ))}
      <div className={s.row}>
        {dimensions.map(([d], i) => (
          <span key={d}>
            {d} {p.dimensions[i] ?? '–'}
          </span>
        ))}
      </div>
    </>
  );
}

export function Editor({
  p,
  deck,
  save,
  back,
  status,
}: {
  p: Practice;
  deck: Deck;
  save: (next: Practice) => void;
  back: () => void;
  status: string;
}) {
  const zoom = useRef<HTMLDialogElement>(null);
  const [slot, pick] = useState<number | null>(null);
  const [warning, warn] = useState('');
  const [copied, copy] = useState('');
  const c = p.cards[p.slot]!;
  function change(patch: Partial<Practice>) {
    warn('');
    save({ ...p, ...patch });
  }
  function go(step: number, index = p.slot) {
    change({ step, slot: index });
    window.scrollTo(0, 0);
  }
  function next() {
    if (p.step === 0 && !p.question.trim()) {
      warn('ใส่คำถามก่อนนะคะ');
      return;
    }
    if (p.step === 1 && p.slot < 3) {
      go(1, p.slot + 1);
      return;
    }
    if (p.step < 3) {
      go(p.step + 1, p.step === 0 ? 0 : p.slot);
      return;
    }
    const issue = missing(p);
    if (issue) {
      go(issue.step, issue.slot);
      warn(issue.message);
      return;
    }
    change({ complete: true });
    window.scrollTo(0, 0);
  }
  function replace(ids: string[]) {
    const cards = ids.map((id, i) => (id === p.cards[i]?.id ? p.cards[i]! : cardNote(id)));
    const losing = p.cards.some(
      (old, i) => old !== cards[i] && (old.meaning || old.symbol || old.score !== null),
    );
    if (
      losing &&
      !confirm('ล้างบันทึกและคะแนนเฉพาะใบที่เปลี่ยนหรือไม่? กรุณาทบทวนคะแนนภาพรวมกับคำตอบอีกครั้ง')
    )
      return;
    change({ cards });
    pick(null);
  }
  function editCard(patch: Partial<typeof c>) {
    change({ cards: p.cards.map((item, i) => (i === p.slot ? { ...item, ...patch } : item)) });
  }
  const score = p.total === null ? 'ยังไม่ได้ให้คะแนนภาพรวม' : p.total + '/100 · ' + level(p.total);
  const backButton = (
    <div className={s.bar}>
      <button className="ghost" onClick={back}>
        ‹ ห้องฝึก
      </button>
      <small role="status">{status}</small>
    </div>
  );
  if (p.complete)
    return (
      <>
        {backButton}
        <article className={s.panel}>
          <strong className={s.tag}>ต้นแบบ · {categories[p.category]}</strong>
          <h1>{p.question}</h1>
          <Spread p={p} deck={deck} />
          <h2>{score}</h2>
          <small>คะแนนเชิงสัญลักษณ์ ไม่ใช่ความน่าจะเป็น</small>
          <p className={s.answer}>{p.answer}</p>
          <div className={s.row}>
            <button
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(p.answer);
                  copy('คัดลอกแล้ว');
                } catch {
                  copy('กดค้างที่คำตอบเพื่อคัดลอก');
                }
              }}
            >
              คัดลอกคำตอบ
            </button>
            <button
              className="ghost"
              onClick={() => {
                save({ ...p, id: crypto.randomUUID(), revision: 0, complete: false, step: 0, slot: 0 });
                window.scrollTo(0, 0);
              }}
            >
              ทำสำเนาเพื่อแก้ไข
            </button>
          </div>
          <div role="status">{copied}</div>
          <Notes p={p} deck={deck} />
          {p.original && (
            <details>
              <summary>ข้อความที่ลองให้คะแนน</summary>
              <p className={s.answer}>{p.original}</p>
              {reviews.map((r, i) => (
                <div key={r}>
                  {r} {p.ratings[i] ?? '–'}/5
                </div>
              ))}
            </details>
          )}
        </article>
      </>
    );
  return (
    <>
      {backButton}
      <nav className={s.steps} aria-label="ขั้นตอน">
        {steps.map((step, i) => (
          <button key={step} aria-current={i === p.step ? 'step' : undefined} onClick={() => go(i)}>
            {step}
          </button>
        ))}
      </nav>
      <div className={s.panel}>
        {p.step !== 0 && (
          <>
            <strong className={s.tag}>
              {categories[p.category]} · ขั้น {p.step + 1}/4
            </strong>
            <h1>{p.question || 'ยังไม่ได้ตั้งคำถาม'}</h1>
          </>
        )}
        {p.step === 0 && (
          <>
            <h1>วันนี้อยากอ่านเรื่องไหน</h1>
            <div className={s.categories}>
              {categories.map((cat, i) => (
                <button
                  key={cat}
                  aria-pressed={p.category === i}
                  onClick={() =>
                    change({
                      category: i,
                      question: prompts.flat().includes(p.question) ? prompts[i]![0]! : p.question,
                    })
                  }
                >
                  {cat}
                </button>
              ))}
            </div>
            <label>
              คำถามฝึก
              <textarea
                rows={2}
                maxLength={300}
                value={p.question}
                placeholder="ลองพิมพ์คำถามสมมติ"
                onChange={(e) => change({ question: e.target.value })}
              />
            </label>
            <details>
              <summary>เลือกคำถามแนะนำ</summary>
              {prompts[p.category]!.map((q) => (
                <button
                  className="ghost"
                  key={q}
                  onClick={(e) => {
                    change({ question: q });
                    e.currentTarget.closest('details')!.open = false;
                  }}
                >
                  {q}
                </button>
              ))}
            </details>
            <div className={s.bar}>
              <h2>ไพ่ 3+1 ใบ</h2>
              <button className="ghost" onClick={() => replace(draw([...deck.keys()]))}>
                สับไพ่ใหม่
              </button>
            </div>
            <Spread p={p} deck={deck} select={pick} />
            <small>แตะที่ไพ่เพื่อเปลี่ยนทีละใบ</small>
            {slot !== null && (
              <Picker
                p={p}
                deck={deck}
                slot={slot}
                choose={(id) => replace(p.cards.map((x, i) => (i === slot ? id : x.id)))}
                close={() => pick(null)}
              />
            )}
          </>
        )}
        {p.step === 1 && (
          <>
            <Spread p={p} deck={deck} select={(i) => go(1, i)} />
            <div className={s.focus}>
              <button className={s.zoom} onClick={() => zoom.current?.showModal()} aria-label="ขยายภาพไพ่">
                <Art deck={deck} id={c.id} />
                ขยายภาพ
              </button>
              <dialog className={s.dialog} ref={zoom} aria-label="ภาพไพ่ขนาดใหญ่">
                <div className={s.bar}>
                  <h2>
                    {positions[p.slot]} · {name(deck, c.id)}
                  </h2>
                  <button className="ghost" onClick={() => zoom.current?.close()}>
                    ปิดภาพ
                  </button>
                </div>
                <Art deck={deck} id={c.id} />
              </dialog>
              <div>
                <small>
                  ใบที่ {p.slot + 1} จาก 4 · {positions[p.slot]}
                </small>
                <h2>{name(deck, c.id)}</h2>
                <p>
                  {
                    [
                      'ที่ผ่านมาเขาตั้งใจหรือลงมือทำอะไร',
                      'ตอนนี้มีอะไรเริ่มขึ้นหรือเปลี่ยนไป',
                      'ถ้าเดินต่อแบบนี้ แนวโน้มจะเป็นอย่างไร',
                      'ใบนี้ช่วยขยายหรือเปลี่ยนคำตอบเดิมตรงไหน',
                    ][p.slot]
                  }
                </p>
              </div>
            </div>
            <label>
              เห็นอะไรในภาพ <small>ถ้ามี เช่น ท่าทาง สิ่งที่ถือ หรือทิศที่มอง</small>
              <textarea
                rows={2}
                maxLength={500}
                value={c.symbol}
                onChange={(e) => editCard({ symbol: e.target.value })}
              />
            </label>
            <label>
              อ่านโยงกับคำถามอย่างไร
              <textarea
                rows={3}
                maxLength={1500}
                value={c.meaning}
                placeholder="เล่าเหมือนกำลังคุยกับคนถาม"
                onChange={(e) => editCard({ meaning: e.target.value })}
              />
            </label>
            <Meter
              title="คะแนนไพ่ใบนี้"
              hint="ข้ามได้ · เต็ม 100"
              value={c.score}
              set={(score) => editCard({ score })}
            />
          </>
        )}
        {p.step === 2 && (
          <>
            <details>
              <summary>ดูคำอ่านทั้ง 4 ใบ</summary>
              <Notes p={p} deck={deck} />
            </details>
            <h2>ประเมิน 5 มิติ</h2>
            <small>เลื่อนหรือพิมพ์คะแนน 0–100 · อุปสรรคยิ่งสูง ยิ่งติดขัด</small>
            {dimensions.map(([title, hint], i) => (
              <Meter
                key={title}
                title={title}
                hint={hint}
                risk={i === 3}
                value={p.dimensions[i]!}
                set={(n) => change({ dimensions: p.dimensions.map((v, j) => (j === i ? n : v)) })}
              />
            ))}
            <div className={s.total}>
              <Meter
                title="คะแนนภาพรวม"
                hint="แม่หมอตัดสินเอง ไม่เฉลี่ยไพ่"
                value={p.total}
                set={(total) => change({ total })}
              />
              <strong>{score}</strong>
              <small>คะแนนเชิงสัญลักษณ์ ไม่ใช่ความน่าจะเป็น</small>
            </div>
          </>
        )}
        {p.step === 3 && (
          <>
            <Spread p={p} deck={deck} />
            <h2>{score}</h2>
            <details>
              <summary>ทบทวนคำอ่านและคะแนน</summary>
              <Notes p={p} deck={deck} />
            </details>
            <label>
              คำตอบฉบับแม่หมอ
              <textarea
                maxLength={6000}
                rows={8}
                value={p.answer}
                onChange={(e) => change({ answer: e.target.value })}
                placeholder="ตอบสิ่งที่เขาถามก่อน แล้วเล่าเหตุผลจากไพ่ทั้ง 4 ใบ ปิดท้ายด้วยคำแนะนำที่ทำได้จริง"
              />
            </label>
            <details>
              <summary>ให้คะแนนข้อความตัวอย่างจาก AI (ข้ามได้)</summary>
              <label>
                วางคำตอบตัวอย่างที่ไม่มีข้อมูลส่วนตัว
                <textarea
                  rows={5}
                  maxLength={6000}
                  value={p.original}
                  onChange={(e) => change({ original: e.target.value, ratings: reviews.map(() => null) })}
                />
              </label>
              {p.original.trim() && (
                <>
                  <small>1 = ควรปรับมาก · 5 = ใช้ได้เลย</small>
                  {reviews.map((r, i) => (
                    <div key={r} className={s.stars}>
                      <strong>{r}</strong>
                      <div>
                        {[1, 2, 3, 4, 5].map((n) => (
                          <button
                            key={n}
                            aria-label={r + ' ' + n}
                            aria-pressed={n === p.ratings[i]}
                            onClick={() =>
                              change({
                                ratings: p.ratings.map((v, j) => (j === i ? (v === n ? null : n) : v)),
                              })
                            }
                          >
                            {n}
                          </button>
                        ))}
                      </div>
                    </div>
                  ))}
                  {!p.answer && (
                    <button className="ghost" onClick={() => change({ answer: p.original })}>
                      ใช้เป็นร่างคำตอบด้านบน
                    </button>
                  )}
                </>
              )}
            </details>
            <small>ต้นแบบเก็บในเบราว์เซอร์นี้เท่านั้น ยังไม่เผยแพร่หรือส่งไปฝึก AI</small>
          </>
        )}
      </div>
      <footer className={s.footer}>
        {warning && (
          <div className="error" role="alert">
            {warning}
          </div>
        )}
        <div>
          <button
            className="ghost"
            onClick={() =>
              p.step === 0
                ? back()
                : p.step === 1 && p.slot > 0
                  ? go(1, p.slot - 1)
                  : go(p.step - 1, p.step === 2 ? 3 : p.slot)
            }
          >
            {p.step === 0 ? 'พักไว้ก่อน' : 'ย้อนกลับ'}
          </button>
          <button onClick={next}>
            {p.step === 1 && p.slot < 3
              ? 'ใบถัดไป · ' + positions[p.slot + 1]
              : ['เริ่มอ่านไพ่', 'ให้คะแนน 5 มิติ', 'เขียนคำตอบต่อ', 'เก็บเป็นต้นแบบ'][p.step]}
          </button>
        </div>
      </footer>
    </>
  );
}
