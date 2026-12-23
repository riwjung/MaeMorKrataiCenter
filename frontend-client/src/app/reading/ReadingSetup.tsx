'use client';

import {useEffect, useRef, useState} from 'react';
import {categoryLabel, intentLabel, readingApi, ReadingError, type Confirm, type Grant, type Options, type Pair, type Saved} from '../../lib/reading-api';
import {classify, rephrase, voices, type ReadingContext} from '../../lib/reading-insight';
import {pilotEnabled, summaryEnabled, type PendingSummary} from '../../lib/summary-pilot';
import {Verification} from './Verification';
import {WelcomeCards} from './CardVisual';
import {AnimatedRabbit} from './Motion';

type Step = 'question' | 'confirm' | 'stop';
const pairKey = (pair: Pair) => pair.category + '/' + pair.question_type;
const problem = (e: unknown) => e instanceof ReadingError ? e.message : 'เกิดข้อผิดพลาด กรุณาลองใหม่';

export function ReadingSetup({reduced, onDraw}: {reduced: boolean; onDraw: (reading: Saved, bearer: string, context: ReadingContext, summary: PendingSummary|null) => void}) {
  const [options, setOptions] = useState<Options | null>(null);
  const [loadAttempt, reload] = useState(0);
  const [step, setStep] = useState<Step>('question');
  const [text, setText] = useState('');
  const [context, setContext] = useState<ReadingContext>(null);
  const [pending, hold] = useState<PendingSummary|null>(null);
  const [consent, allow] = useState(false);
  const [personalize, setPersonalize] = useState(true);
  const alternative = rephrase(text);
  const [suggestion, setSuggestion] = useState('');
  const [pairId, setPair] = useState('');
  const [status, setStatus] = useState('');
  const [grant, setGrant] = useState<Grant | null>(null);
  const [retryCommand, setRetryCommand] = useState<Confirm | null>(null);
  const [token, setToken] = useState('');
  const [widgetKey, resetWidget] = useState(0);
  const [message, setMessage] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const lock = useRef(false);
  const title = useRef<HTMLHeadingElement>(null);
  const selected = options?.supported_pairs.find(p => pairKey(p) === pairId);
  const topic = context && selected?.category === voices[context].category ? context : null;
  const length = Array.from(text.trim()).length;
  useEffect(() => {
    let live = true;
    readingApi.options().then(value => { if (live) setOptions(value); })
      .catch(e => { if (live) setError(problem(e)); });
    return () => { live = false; };
  }, [loadAttempt]);
  useEffect(() => { title.current?.focus({preventScroll:true}); }, [step]);

  function fresh(note: string, updated?: Options | null) {
    hold(null); allow(false); setContext(null); setPersonalize(true);
    setGrant(null); setRetryCommand(null); setStatus(''); setPair(''); setStep('question');
    setText(''); setSuggestion(''); setToken(''); resetWidget(n => n + 1);
    setError(''); setMessage(note);
    if (updated) setOptions(updated);
    else { setOptions(null); reload(n => n + 1); }
  }
  async function submit() {
    if (lock.current || !options) return;
    lock.current = true; setBusy(true); setError('');
    try {
      if (step === 'question') {
        if ((!token && !pilotEnabled()) || (!suggestion && (length < 1 || length > 300))) return;
        const proof = pilotEnabled() ? 'fixture' : token;
        setToken(''); resetWidget(n => n + 1);
        const outcome = await readingApi.intake(suggestion ? {suggestion_id:suggestion} : {question_text:text.trim()}, proof);
        setMessage(outcome.message);
        if (outcome.options) {
          setOptions(outcome.options);
          if (!outcome.options.suggestions.some(item => item.id === suggestion)) setSuggestion('');
        }
        if (outcome.action === 'stop') {
          setStep('stop');
          if (outcome.reason !== 'equivocal') setText('');
          setSuggestion('');
          return;
        }
        if (outcome.action === 'revise' || !outcome.confirmation) {
          if (outcome.reason === 'suggestion_unavailable') setSuggestion('');
          return;
        }
        hold(summaryEnabled() && !suggestion && outcome.recommendation && outcome.summary_proof
          ? {question_text:text.trim(),summary_proof:outcome.summary_proof} : null);
        allow(false);
        setContext(suggestion ? null : classify(text));
        setGrant(outcome.confirmation);
        setPair(outcome.recommendation ? pairKey(outcome.recommendation) : '');
        setStatus(''); setText(''); setStep('confirm');
        return;
      }
      if (step !== 'confirm' || !grant) return;
      if (!retryCommand && grant.expires_at <= Date.now() / 1000) {
        fresh('หมดเวลายืนยัน กรุณาส่งคำถามอีกครั้ง'); return;
      }
      if (!retryCommand && (!selected || (selected.category === 'love' && !status))) return;
      const command = retryCommand ?? {
        intake_id: grant.intake_id, release_generation: options.release_generation,
        selection: {...selected!, relationship_status: selected!.category === 'love' ? status : null},
      };
      // The server may have committed a draw even if the response never reached this tab.
      setRetryCommand(command);
      const saved = await readingApi.confirm(command, grant.bearer);
      onDraw(saved, grant.bearer, personalize ? topic : null, consent && saved.baseline.result.status === 'answered' ? pending : null);
    } catch (e) {
      if (step === 'confirm' && e instanceof ReadingError) {
        const correction = e.correction;
        if (e.status === 404 || correction?.action === 'rescreen') {
          fresh('กรุณาส่งคำถามและยืนยันตัวตนอีกครั้ง', correction?.options); return;
        }
        if (correction?.options) {
          hold(null); allow(false); setOptions(correction.options); setRetryCommand(null); setPair(''); setStatus('');
          setMessage(correction.action === 'reconfirm' ? 'ตำรามีการเปลี่ยนแปลง กรุณาตรวจตัวเลือกและยืนยันอีกครั้ง' : 'กรุณาเลือกข้อมูลใหม่แล้วยืนยันอีกครั้ง');
          return;
        }
        if (e.status === 400 || e.status === 403 || e.status === 409) {
          fresh(e.message + ' กรุณาส่งคำถามใหม่'); return;
        }
      }
      setError(problem(e));
    } finally { lock.current = false; setBusy(false); }
  }
  return <section className="ritual-setup is-question">
    <div className="ritual-conversation">
      <h1 ref={title} tabIndex={-1}>{step === 'stop' ? 'ผลการตรวจคำถาม' : step === 'confirm' ? 'ยืนยันก่อนเปิดไพ่' : 'วันนี้มีเรื่องไหนในใจที่อยากลองเปิดไพ่คุยกันไหมคะ'}</h1>
      {message && <p role="status" className="reading-copy">{message}</p>}
      {error && <p role="alert">{error}</p>}
      {!options ? <>{error ? <button className="ritual-primary" onClick={() => { setError(''); reload(n => n + 1); }}>ลองเชื่อมต่ออีกครั้ง</button> : <p>กำลังโหลดตัวเลือก…</p>}</> :
        step === 'stop' ? <>
          {text && <>
            {alternative ? <p className="reading-copy">ลองแก้เป็น “{alternative}” แล้วส่งให้ตรวจอีกครั้งนะคะ</p> :
              <p className="reading-copy">ลองถามถึงผลของทางเลือกเดียว โดยระบุเรื่องที่อยากรู้ให้ชัดเจนขึ้นนะคะ</p>}
            <button className="ritual-primary" onClick={() => {
              setMessage(''); setStep('question');
            }}>แก้คำถามเดิม</button>
          </>}
          <button className="ritual-back" onClick={() => fresh('')}>ตั้งคำถามใหม่</button>
        </> :
        <form onSubmit={event => { event.preventDefault(); void submit(); }}>
          <fieldset className="reading-fields" disabled={busy}>
            {step === 'question' ? <>
              {pilotEnabled() && <div className="reading-suggestion">
                <p>โหมดจำลอง · เลือกคำถามตัวอย่าง</p>
                {['จะได้เงินล้านไหม','เงินที่หามาได้ทำไมเก็บไม่อยู่','ช่วงนี้ burnout ควรเปลี่ยนงานดีไหม'].map(q=>
                  <button key={q} type="button" className="ritual-back" onClick={()=>setText(q)}>{q}</button>)}
              </div>}
              {options.suggestions.length > 0 && <label>คำถามแนะนำ
                <select value={suggestion} onChange={e => { setSuggestion(e.target.value); setText(''); setMessage(''); }}>
                  <option value="">เลือกคำถามแนะนำ</option>
                  {options.suggestions.map(s => <option key={s.id} value={s.id}>{s.text}</option>)}
                </select></label>}
              <label>หรือพิมพ์คำถามของคุณ
                <textarea readOnly={pilotEnabled()} rows={3} placeholder="ลองเล่าเรื่องที่อยากรู้สั้น ๆ ทีละเรื่องนะคะ" value={text} onChange={e => { setText(e.target.value); setSuggestion(''); setMessage(''); }} />
                <small>{length} / 300 ตัวอักษร</small></label>
              {alternative && <div className="reading-suggestion">
                <p>ลองถามแบบนี้ไหมคะ</p><p>“{alternative}”</p>
                <button type="button" className="ritual-back" onClick={() => setText(alternative)}>ใช้ประโยคนี้</button>
              </div>}
              {!pilotEnabled() && <Verification key={widgetKey} onToken={setToken}/>}
              <button className="ritual-primary" disabled={(!token && !pilotEnabled()) || (!suggestion && (!length || length > 300))}>ส่งคำถาม</button>
            </> : <>
              <label>หมวดและประเภทคำถาม
                <select required value={selected ? pairId : ''} disabled={!!retryCommand || pilotEnabled()} onChange={e => { hold(null); allow(false); setPair(e.target.value); setStatus(''); }}>
                  <option value="">เลือกหมวดและประเภทคำถาม</option>
                  {options.supported_pairs.map(p => <option key={pairKey(p)} value={pairKey(p)}>{categoryLabel[p.category]} · {intentLabel[p.question_type]}</option>)}
                </select></label>
              {selected?.category === 'love' && <label>สถานะความสัมพันธ์
                <select required value={status} disabled={!!retryCommand} onChange={e => setStatus(e.target.value)}>
                  <option value="">เลือกสถานะความสัมพันธ์</option>
                  {options.relationship_statuses.map(s => <option key={s.key} value={s.key}>{s.label}</option>)}
                </select></label>}
              {pending && <label className="reading-topic">
                <input type="checkbox" checked={consent} disabled={!!retryCommand} onChange={e=>{
                  allow(e.target.checked);
                  if (!e.target.checked) hold(null);
                }}/>
                <span>ให้ AI สรุปไพ่ตามคำถามของฉัน
                  <small>{pilotEnabled()
                    ? 'โหมดจำลองในเครื่อง ใช้คำถามตัวอย่างกับผลไพ่เมื่อเปิดใบที่ 4 ไม่มีการส่งให้ AI จริง สรุปนี้ดูได้เฉพาะครั้งนี้และไม่เก็บในสมุด'
                    : 'เมื่อเปิดใบที่ 4 ระบบจะส่งคำถามนี้พร้อมคำอ่านไปให้ AI ของ Cloudflare สรุปอีกครั้ง สรุปนี้ดูได้เฉพาะครั้งนี้ ไม่เก็บในสมุดคำทำนายหรือประวัติ'}</small>
                </span>
              </label>}
              {topic && !pending && <label className="reading-topic">
                <input type="checkbox" checked={personalize} disabled={!!retryCommand}
                  onChange={e => setPersonalize(e.target.checked)}/>
                <span>เชื่อมคำอ่านใบที่สี่กับเรื่อง “{voices[topic].label}”
                  <small>สรุปในแท็บนี้เท่านั้น หากหัวข้อไม่ตรงใจ เอาเครื่องหมายออกได้ค่ะ</small>
                </span>
              </label>}
              <p>หากปิดหรือโหลดหน้านี้ใหม่ คุณจะกลับมาเปิดผลอ่านครั้งนี้ไม่ได้</p>
              <button className="ritual-primary" disabled={!selected || (selected.category === 'love' && !status)}>
                {retryCommand ? 'ลองรับไพ่ชุดเดิมอีกครั้ง' : 'ยืนยันและเปิดไพ่สามใบ'}
              </button>
              {!retryCommand && <button className="ritual-back" type="button" onClick={() => fresh('')}>กลับไปตั้งคำถาม</button>}
            </>}
          </fieldset>
        </form>}
      {busy && <p role="status">กำลังดำเนินการ…</p>}
    </div>
    <aside className="ritual-welcome-art" aria-hidden="true"><div className="ritual-arch"><AnimatedRabbit size="portrait" motion={!reduced}/></div><WelcomeCards motion={!reduced}/></aside>
  </section>;
}
