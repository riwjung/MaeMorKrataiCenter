import { useState, type FormEvent } from 'react';
import {
  CONFIRM_GROUPS,
  GEMINI_REVIEW_PREFIX,
  GEMINI_REVIEW_REF,
  MAX_RELEASE_BYTES,
  RELEASE_ID,
  type Confirmation,
  type ConfirmationGroup,
  type Readiness,
  type ReleaseList,
} from '@/lib/knowledge-api.ts';

const UTF8 = new TextEncoder();
const CONTROL = /\p{Cc}/u;

const GROUP_LABEL: Record<ConfirmationGroup, string> = {
  love: 'ความรัก',
  work: 'การงาน',
  money: 'การเงิน',
  life: 'ภาพรวมชีวิต',
  rules: 'กติกาการอ่านไพ่',
};

interface UploadProps {
  disabled: boolean;
  existingId?: string;
  releases: ReleaseList['releases'];
  onUpload: (id: string, file: File, source?: string) => Promise<void>;
}

export function UploadReleaseForm({ disabled, existingId, releases, onUpload }: UploadProps) {
  const [id, setId] = useState(existingId ?? '');
  const [source, setSource] = useState('');
  const [file, setFile] = useState<File>();
  const [reading, setReading] = useState(false);
  const [error, setError] = useState('');

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (disabled || reading) return;
    const target = id.trim();
    setError('');
    if (!RELEASE_ID.test(target)) {
      setError('รหัสชุดความรู้ใช้ a–z, 0–9, ขีดกลาง หรือขีดล่าง ความยาว 1–64 ตัวอักษร');
      return;
    }
    if (!existingId && releases.some((release) => release.release_id === target)) {
      setError('มีรหัสนี้อยู่แล้ว เปิดชุดนั้นเพื่อแทนที่ร่าง หรือเลือกรหัสใหม่');
      return;
    }
    if (!file) {
      setError('เลือกไฟล์ JSON ก่อนอัปโหลด');
      return;
    }
    if (file.size > MAX_RELEASE_BYTES) {
      setError('ไฟล์ใหญ่เกิน 2 MiB (2,097,152 ไบต์)');
      return;
    }
    setReading(true);
    try {
      const text = new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer());
      const value: unknown = JSON.parse(text);
      if (value === null || typeof value !== 'object' || Array.isArray(value)) {
        setError('ไฟล์ต้องเป็น JSON ที่มีออบเจ็กต์อยู่ชั้นนอกสุด');
        return;
      }
      if (!('release_id' in value) || value.release_id !== target) {
        setError('รหัส release_id ในไฟล์ต้องตรงกับรหัสชุดความรู้');
        return;
      }
      await onUpload(target, file, source || undefined);
    } catch {
      setError('อ่านไฟล์ JSON ไม่ได้ ตรวจรูปแบบไฟล์แล้วเลือกใหม่');
    } finally {
      setReading(false);
    }
  }

  return (
    <form onSubmit={(event) => void submit(event)}>
      <fieldset className="knowledge-fields" disabled={disabled || reading}>
        {!existingId ? (
          <>
            <div className="field">
              <label htmlFor="release-id">รหัสชุดความรู้</label>
              <input id="release-id" value={id} maxLength={64} onChange={(event) => setId(event.target.value)} required spellCheck={false} />
            </div>
            <div className="field">
              <label htmlFor="release-source">คัดหลักฐานยืนยันจากชุดเดิม (ถ้ามี)</label>
              <select id="release-source" value={source} onChange={(event) => setSource(event.target.value)}>
                <option value="">ไม่เลือกชุดอ้างอิง</option>
                {releases.map((release) => <option key={release.release_id}>{release.release_id}</option>)}
              </select>
              <small className="muted">คัดเฉพาะหลักฐานของข้อมูลที่เหมือนเดิม</small>
            </div>
          </>
        ) : null}
        <div className="field">
          <label htmlFor="release-file">ไฟล์ชุดความรู้ JSON</label>
          <input id="release-file" type="file" accept=".json,application/json" onChange={(event) => setFile(event.target.files?.[0])} required />
          <small className="muted">ขนาดสูงสุด 2 MiB</small>
        </div>
        {error ? <p className="field-error" role="alert">{error}</p> : null}
        <button type="submit">{existingId ? 'แทนที่ร่างด้วยไฟล์นี้' : 'อัปโหลดเป็นร่าง'}</button>
      </fieldset>
    </form>
  );
}

interface ConfirmationProps {
  disabled: boolean;
  revision: number;
  readiness: Readiness;
  allowGeminiRef: boolean;
  onConfirm: (input: Confirmation) => Promise<void>;
}

function splitRecords(value: string): string[] {
  return value.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
}

export function ConfirmationForm({ disabled, revision, readiness, allowGeminiRef, onConfirm }: ConfirmationProps) {
  const [reviewRef, setReviewRef] = useState('');
  const [recordText, setRecordText] = useState('');
  const [selectedRecord, setSelectedRecord] = useState('');
  const [groups, setGroups] = useState<ConfirmationGroup[]>([]);
  const [error, setError] = useState('');
  const pendingRecords = Array.from(new Set(readiness.issues.filter((issue) => issue.code === 'unconfirmed').map((issue) => issue.record)));
  const records = splitRecords(recordText);

  function submit(event: FormEvent) {
    event.preventDefault();
    if (disabled) return;
    setError('');
    const reference = reviewRef.trim();
    if (!reference || CONTROL.test(reviewRef) || UTF8.encode(reference).length > 128) {
      setError('กรอกหลักฐานอ้างอิงไม่เกิน 128 ไบต์ โดยไม่มีอักขระควบคุม');
      return;
    }
    if (reference.startsWith(GEMINI_REVIEW_PREFIX) && (!allowGeminiRef || !reference.includes('reader review pending'))) {
      setError('หลักฐานอ้างอิงนี้ใช้สำหรับเจ้าของยืนยันร่าง Gemini ในเครื่องหรือ staging และต้องระบุว่ารอแม่หมอตรวจ');
      return;
    }
    if (!records.length && !groups.length) {
      setError('เลือกอย่างน้อยหนึ่งหมวดหรือกรอกรหัสรายการที่ต้องการยืนยัน');
      return;
    }
    if (new Set(records).size !== records.length) {
      setError('มีรหัสรายการซ้ำ กรุณาเก็บแต่ละรหัสไว้เพียงครั้งเดียว');
      return;
    }
    void onConfirm({
      revision,
      review_ref: reference,
      ...(groups.length ? { groups } : {}),
      ...(records.length ? { records } : {}),
    });
  }

  return (
    <form onSubmit={submit}>
      <fieldset className="knowledge-fields" disabled={disabled}>
        <legend>ยืนยันรายการในฉบับนี้</legend>
        <div className="knowledge-groups">
          {CONFIRM_GROUPS.map((group) => (
            <label key={group} className="check">
              <input type="checkbox" checked={groups.includes(group)} onChange={(event) => {
                setGroups(event.target.checked ? [...groups, group] : groups.filter((item) => item !== group));
              }} />
              {GROUP_LABEL[group]}
            </label>
          ))}
        </div>
        {pendingRecords.length ? (
          <div className="field">
            <label htmlFor="pending-record">เลือกรายการที่รอยืนยัน</label>
            <div className="knowledge-inline">
              <select id="pending-record" value={selectedRecord} onChange={(event) => setSelectedRecord(event.target.value)}>
                <option value="">เลือกรหัสรายการ</option>
                {pendingRecords.map((record) => <option key={record}>{record}</option>)}
              </select>
              <button type="button" className="ghost" disabled={!selectedRecord || records.includes(selectedRecord)}
                onClick={() => { setRecordText([...records, selectedRecord].join('\n')); setSelectedRecord(''); }}>
                เพิ่มรหัส
              </button>
            </div>
          </div>
        ) : null}
        <div className="field">
          <label htmlFor="confirm-records">รหัสรายการที่ยืนยัน</label>
          <textarea id="confirm-records" rows={3} value={recordText} onChange={(event) => setRecordText(event.target.value)} spellCheck={false} />
          <small className="muted">ใส่หนึ่งรหัสต่อบรรทัด ชื่อไพ่ ป้ายสถานะ และแม่แบบต้องยืนยันรายรายการ</small>
        </div>
        <div className="field">
          <label htmlFor="review-ref">หลักฐานอ้างอิงการตรวจ</label>
          <input id="review-ref" value={reviewRef} onChange={(event) => setReviewRef(event.target.value)} required />
          <small className="muted">{UTF8.encode(reviewRef.trim()).length} / 128 ไบต์</small>
          {allowGeminiRef ? (
            <button type="button" className="ghost" onClick={() => setReviewRef(GEMINI_REVIEW_REF)}>ใช้ข้อความอ้างอิงสำหรับร่าง Gemini</button>
          ) : null}
        </div>
        {error ? <p className="field-error" role="alert">{error}</p> : null}
        <button type="submit">บันทึกการยืนยัน</button>
      </fieldset>
    </form>
  );
}
