'use client';

import Link from 'next/link';
import {useEffect, useReducer, useRef, useState} from 'react';
import {initialSession, sessionReducer} from '../../lib/reading';
import {categoryLabel, intentLabel, positionLabel, readingApi, ReadingError, type Saved, type StageText} from '../../lib/reading-api';
import {useMasterData} from '../../lib/master-data';
import {Face, ShuffleDeck, Table} from './Table';
import {DeckScene, type DeckPhase} from './DeckScene';
import {insight, type ReadingContext} from '../../lib/reading-insight';
import {summarize, type PendingSummary, type Summary} from '../../lib/summary-pilot';
import SaveReading from '../account/SaveReading';
import {ReadingSetup} from './ReadingSetup';
import './reading.css';
import './motion.css';

type Session = {reading: Saved; bearer: string; context: ReadingContext};

export default function ReadingPage() {
  const pending = useRef<PendingSummary|null>(null);
  const [session, setSession] = useState<Session | null>(null);
  const [systemReduced, setReduced] = useState(false);
  const [paused, setPaused] = useState(false);
  useEffect(() => {
    const media = matchMedia('(prefers-reduced-motion: reduce)');
    const update = () => setReduced(media.matches);
    update(); media.addEventListener('change', update);
    return () => media.removeEventListener('change', update);
  }, []);
  const reduced = systemReduced || paused;
  return <main className="ritual" data-reduced={reduced}>
    <header className="ritual-header">
      <Link className="ritual-home" href="/" aria-label="กลับหน้าแรกแม่หมอกระต่าย"><span aria-hidden="true">←</span> แม่หมอกระต่าย</Link>
      {process.env.NEXT_PUBLIC_MEMBERS === '1' && <a className="reading-account" href="/account/" target="_blank" rel="noopener noreferrer">สมุดคำทำนาย ↗</a>}
      <button className="ritual-motion-toggle" aria-pressed={paused} disabled={systemReduced} onClick={() => setPaused(!paused)}>
        {systemReduced ? 'ลดการเคลื่อนไหวตามอุปกรณ์' : paused ? 'เล่นภาพเคลื่อนไหว' : 'หยุดภาพเคลื่อนไหว'}
      </button>
    </header>
    {session ? <ReadingRoom session={session} reduced={reduced} pending={pending} onEnd={() => {pending.current=null; setSession(null);}} /> :
      <ReadingSetup reduced={reduced} onDraw={(reading, bearer, context, summary) => {pending.current=summary; setSession({reading, bearer, context});}}/>}
  </main>;
}

function StageCopy({result}: {result: StageText}) {
  return <>{result.status === 'needs_owner' && <p role="status">คำอ่านส่วนนี้รอเจ้าของตำราตรวจสอบ</p>}
    {result.text_th.map((line,i) => <p key={i} className="reading-copy">{line}</p>)}</>;
}

function ReadingRoom({session, reduced, onEnd, pending}: {pending: React.RefObject<PendingSummary|null>; session: Session; reduced: boolean; onEnd: () => void}) {
  const [reading, setReading] = useState(session.reading);
  const [draw, dispatch] = useReducer(sessionReducer, initialSession);
  const [webgl, setWebgl] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [unavailable, setUnavailable] = useState(false);
  const lock = useRef(false);
  const dialog = useRef<HTMLDialogElement>(null);
  const title = useRef<HTMLHeadingElement>(null);
  const {cards} = useMasterData();
  const stage = draw.phase;
  const [summary, display] = useState<Summary|null>(null);
  const [waiting, wait] = useState(false);
  const active = useRef<AbortController|null>(null);
  useEffect(() => {
    const clear = () => {active.current?.abort(); pending.current=null; display(null); wait(false);};
    window.addEventListener('pagehide',clear);
    return () => {active.current?.abort(); window.removeEventListener('pagehide',clear);};
  },[pending]);
  function requestSummary(saved:Saved) {
    const input = pending.current;
    pending.current=null;
    if (!input || !saved.expansion) return;
    const controller = new AbortController();
    active.current=controller;
    wait(true);
    const timeout=setTimeout(()=>controller.abort(),11000); // server waits up to 10 s (SPEC-006 §3.5)
    void summarize(saved, session.bearer, input, controller.signal)
      .then(result=>{if(!controller.signal.aborted) display(result);})
      .catch(()=>{})
      .finally(()=>{clearTimeout(timeout); if(active.current===controller) wait(false);});
  }
  const note = !summary && stage === 'reading' ? insight(reading, session.context) : null;
  const shuffling = stage === 'gathering' || stage === 'shuffling';
  const deck3d = webgl && !reduced;
  const opened = draw.opened.filter(Boolean).length;
  useEffect(() => {
    if (stage !== 'revealing') return;
    const timer = setTimeout(() => dispatch({type:'NEXT_REVEAL'}), reduced ? 0 : 650);
    return () => clearTimeout(timer);
  }, [stage, opened, reduced]);
  useEffect(() => { title.current?.focus({preventScroll:true}); }, [stage]);
  async function update(action: 'get' | 'expand' | 'delete') {
    if (lock.current) return;
    lock.current = true; setBusy(true); setError('');
    try {
      if (action === 'delete') {
        active.current?.abort(); pending.current=null; display(null);
        await readingApi.delete(reading.id, session.bearer);
        onEnd();
      } else {
        const saved = await readingApi[action](reading.id, session.bearer);
        setReading(saved);
        if (action==='expand') requestSummary(saved);
      }
    } catch (e) {
      if (e instanceof ReadingError && e.status === 404) { active.current?.abort(); pending.current=null; display(null); setUnavailable(true); }
      setError(action === 'expand' && e instanceof ReadingError && e.status === 409 ?
        'ยังเปิดไพ่ขยายไม่ได้ กรุณาตรวจผลไพ่สามใบอีกครั้ง' : e instanceof ReadingError ? e.message : 'กรุณาลองใหม่');
    } finally { lock.current = false; setBusy(false); }
  }
  const heading = shuffling ? 'กระต่ายกำลังสับไพ่ให้คุณ' : stage === 'selecting' || stage === 'spreading' ?
    'เลือกไพ่ลงในสามตำแหน่ง' : stage === 'reading' ? 'คำทำนายของคุณ' : 'ไพ่ทั้งสามใบของคุณ';
  const expansion = reading.expansion;
  if (unavailable) return <section className="ritual-experience"><p role="alert">{error}</p><button className="ritual-primary" onClick={onEnd}>ตั้งคำถามใหม่</button></section>;
  return <section className="ritual-experience" data-phase={stage}>
    <p className="ritual-category-badge">{categoryLabel[reading.selection.category]} · {intentLabel[reading.selection.question_type]}</p>
    <h1 ref={title} tabIndex={-1}>{heading}</h1>
    {shuffling ? <>
      <ShuffleDeck stopping={stage === 'gathering'} reduced={reduced} external={deck3d} onStop={() => dispatch({type:'STOP'})} onGathered={() => dispatch({type:'GATHERED'})}/>
      <button className="ritual-primary" disabled={stage === 'gathering'} onClick={() => dispatch({type:'STOP'})}>หยุดสับไพ่</button>
    </> : <Table session={draw} drawn={reading.baseline.cards} reduced={reduced} external={deck3d}
      onPick={(id,slot) => dispatch({type:'PICK',id,slot})} onRemove={id => dispatch({type:'REMOVE',id})}
      onOpen={slot => dispatch({type:'OPEN',slot})} onReveal={() => dispatch({type:'REVEAL'})} onSpread={() => dispatch({type:'SPREAD'})}/>}
    {deck3d && (shuffling || stage === 'spreading' || stage === 'selecting') &&
      <DeckScene phase={stage as DeckPhase} onFail={() => setWebgl(false)} onGathered={() => dispatch({type:'GATHERED'})} onSpread={() => dispatch({type:'SPREAD'})}/>}
    {stage === 'locked' && <button className="ritual-primary" onClick={() => dispatch({type:'UNLOCK'})}>อ่านคำทำนาย</button>}
    {stage === 'reading' && <section className="ritual-result" aria-label="คำทำนายจากตำรา">
      <article className="ritual-summary"><h2>คำทำนายจากไพ่สามใบ</h2><StageCopy result={reading.baseline.result}/></article>
      {expansion ? <article className="ritual-summary">
        <h2>ไพ่ขยาย · {expansion.card.display_name}</h2>
        <div className="reading-fourth"><Face card={{name:expansion.card.display_name, art:cards.find(card => card.id === expansion.card.card_key)?.art ?? null}}/></div>
        {note && !expansion.advice_target
          ? <p className="reading-copy">อ่านคำขยายและข้อสรุปด้านล่างได้เลยค่ะ</p>
          : <StageCopy result={note ? {...expansion.result, text_th:expansion.result.text_th.slice(0,-1)} : expansion.result}/>}
        {expansion.advice_target && <p>คำแนะนำสำหรับตำแหน่ง{positionLabel[expansion.advice_target]}</p>}
      </article> : <button className="ritual-primary" disabled={busy || reading.baseline.result.status === 'needs_owner'} onClick={() => void update('expand')}>เปิดไพ่ใบที่สี่</button>}
      {waiting && <p role="status">กำลังเรียบเรียงสรุปจำลอง…</p>}
      {summary && expansion && <article className="ritual-summary reading-insight" aria-label="สรุปตามคำถาม">
        <small>สรุปด้วย AI จากไพ่ของคุณ · ตัวอย่างจำลอง</small>
        <h2>แม่หมอกระต่ายอยากบอกคุณว่า…</h2>
        <p className="reading-copy">{summary.answer_th}</p>
        <blockquote><p className="reading-copy">{summary.reasoning_th}</p></blockquote>
        <p className="reading-copy">{summary.next_step_th}</p>
        <small>ดูได้เฉพาะครั้งนี้ สมุดคำทำนายเก็บเฉพาะผลไพ่เดิม</small>
      </article>}
      {note && expansion && <article className="ritual-summary reading-insight" aria-label="สรุปสำหรับคุณ">
        <h2>แม่หมอกระต่ายอยากบอกคุณว่า…</h2>
        <p className="reading-copy">{note.voice.intro}</p>
        <blockquote>
          {note.evidence && <>
            <strong>จากไพ่ตำแหน่ง{positionLabel[note.evidence.card.position]} · {note.evidence.card.display_name}</strong>
            <p className="reading-copy">{note.evidence.text}</p>
          </>}
          <strong>จากไพ่ขยาย · {expansion.card.display_name}</strong>
          {note.conclusion.map((line,i) => <p key={i} className="reading-copy">{line}</p>)}
        </blockquote>
        <p className="reading-copy">{note.voice.reflection}</p>
        <small>ข้อคิดประกอบคำอ่าน · เลือกตามหัวข้อที่คุณยืนยันในแท็บนี้</small>
      </article>}
      {error && <p role="alert">{error}</p>}
      {busy && <p role="status">กำลังดำเนินการ…</p>}
      <p className="ritual-result-note">ตำรา {reading.release_id} · เก็บผลถึง {new Date(reading.expires_at * 1000).toLocaleDateString('th-TH')}</p>
      {process.env.NEXT_PUBLIC_MEMBERS === '1' && <SaveReading id={reading.id} proof={session.bearer}/>}
      <div className="reading-actions">
        <button className="ritual-back" disabled={busy} onClick={() => void update('get')}>โหลดผลอ่านอีกครั้ง</button>
        <button className="ritual-back" disabled={busy} onClick={() => dialog.current?.showModal()}>ลบผลอ่าน</button>
        <button className="ritual-back" disabled={busy} onClick={onEnd}>ตั้งคำถามใหม่</button>
      </div>
      <dialog ref={dialog} aria-labelledby="reading-delete"><h2 id="reading-delete">ลบผลอ่านครั้งนี้?</h2>
        <p>เมื่อลบแล้วจะเปิดผลอ่านนี้อีกไม่ได้</p><form method="dialog" className="reading-actions">
          <button className="ritual-back" autoFocus>เก็บผลอ่านไว้</button>
          <button className="ritual-primary" onClick={() => void update('delete')}>ยืนยันลบผลอ่าน</button>
        </form></dialog>
    </section>}
  </section>;
}
