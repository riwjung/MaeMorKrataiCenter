import { useEffect, useRef, useState } from 'react';
import { useAuth } from '@/components/auth.tsx';
import { ApiError, thaiError } from '@/lib/errors.ts';
import { API_URL } from '@/lib/config.ts';
import type { ReleaseList, UploadJob } from '@/lib/knowledge-api.ts';
import { UploadReleaseForm } from './release-forms.tsx';
import { Diagnostics } from './release-feedback.tsx';

type Props = {
  releases: ReleaseList['releases'];
  existing?: { release_id: string; revision: number };
  disabled: boolean;
  run: (action: () => Promise<string | void>, refresh?: boolean) => Promise<void>;
  onCommitted: (id: string) => Promise<void>;
};

async function digest(file: File) {
  const hash = await crypto.subtle.digest('SHA-256', await file.arrayBuffer());
  return Array.from(new Uint8Array(hash), byte => byte.toString(16).padStart(2, '0')).join('');
}

function unfinished(job: UploadJob) {
  return job.state === 'receiving' || job.state === 'validating' || job.state === 'verified';
}

export function ResumableUpload({ releases, existing, disabled, run, onCommitted }: Props) {
  const { admin, me } = useAuth();
  const jobs = admin.knowledge.uploads;
  const [job, setJob] = useState<UploadJob>();
  const [loading, setLoading] = useState(true);
  const [problem, setProblem] = useState('');
  const [running, setRunning] = useState(false);
  const [pausing, setPausing] = useState(false);
  const [file, setFile] = useState<File>();
  const [open, setOpen] = useState(false);
  const fingerprint = useRef<{ id: string; hash: string } | null>(null);
  const stop = useRef(false);
  const mounted = useRef(false);
  const storageKey = 'mmk:upload:' + API_URL + ':' + me?.id;

  useEffect(() => {
    mounted.current = true;
    let cancelled = false;
    jobs.list().then(list => {
      if (!cancelled) setJob(list.find(unfinished));
    }).catch(error => {
      if (!cancelled) setProblem(thaiError(error));
    }).finally(() => {
      if (!cancelled) setLoading(false);
    });
    return () => { cancelled = true; mounted.current = false; stop.current = true; };
  }, [jobs]);

  async function execute(action: () => Promise<void>) {
    await run(async () => {
      setProblem('');
      setRunning(true);
      setPausing(false);
      stop.current = false;
      try {
        await action();
      } catch (error) {
        if (!mounted.current) return;
        if (error instanceof ApiError && error.status === 404) {
          setJob(undefined);
          setFile(undefined);
          setProblem('ไม่พบงานหรือหมดเวลาแล้ว กรุณาเริ่มใหม่');
        } else if (error instanceof ApiError && error.status === 409) {
          setProblem('งานหรือร่างมีการเปลี่ยนแปลง โหลดหน้าซ้ำเพื่อตรวจสถานะล่าสุด');
        } else {
          setProblem(thaiError(error) + ' ลองทำต่อ หรือโหลดหน้าใหม่เพื่อดูสถานะที่บันทึกไว้');
        }
      } finally {
        if (mounted.current) setRunning(false);
      }
    }, false);
  }

  async function processJob(current: UploadJob, original?: File) {
    while (mounted.current) {
      setJob(current);
      if (!unfinished(current)) {
        setFile(undefined);
        fingerprint.current = null;
        try { localStorage.removeItem(storageKey + ':' + current.upload_id); } catch { /* Storage may be disabled. */ }
        if (current.state === 'committed') await onCommitted(current.release_id);
        return;
      }
      if (stop.current) return;
      if (current.state === 'receiving') {
        const offset = current.accepted_bytes;
        if (offset === current.payload_bytes) {
          current = await jobs.seal(current.upload_id);
        } else {
          if (!original) return;
          current = await jobs.part(current, original.slice(offset, offset + current.part_bytes));
        }
      } else {
        current = await jobs.advance(current);
      }
    }
  }

  function start(id: string, original: File, source?: string) {
    return execute(async () => {
      const sha256 = await digest(original);
      if (!mounted.current || stop.current) return;
      const input = {
        release_id: id, sha256, payload_bytes: original.size, idempotency_key: crypto.randomUUID(),
        ...(existing ? { revision: existing.revision } : { source }),
      };
      let started: UploadJob;
      try {
        started = await jobs.start(input);
      } catch (error) {
        // Replay the same intent if the response was lost after admission.
        if (!(error instanceof ApiError) || (error.status !== 0 && error.status < 500) || !mounted.current) throw error;
        started = await jobs.start(input);
      }
      fingerprint.current = { id: started.upload_id, hash: sha256 };
      // The status API deliberately omits the file digest. Keep only a local fingerprint.
      try { localStorage.setItem(storageKey + ':' + started.upload_id, sha256); } catch { /* Keep the File in memory. */ }
      setFile(original);
      await processJob(started, original);
    });
  }

  function resume(saved: UploadJob) {
    return execute(async () => {
      const current = await jobs.get(saved.upload_id);
      setJob(current);
      if (current.state === 'receiving' && current.accepted_bytes < current.payload_bytes) {
        if (!file || file.size !== current.payload_bytes) {
          setProblem('เลือกไฟล์เดิม ขนาด ' + current.payload_bytes.toLocaleString() + ' ไบต์');
          return;
        }
        let expected = fingerprint.current?.id === current.upload_id ? fingerprint.current.hash : null;
        try { expected ??= localStorage.getItem(storageKey + ':' + current.upload_id); } catch { /* No persisted fingerprint. */ }
        if (!expected) {
          setProblem('ไม่พบข้อมูลตรวจไฟล์เดิม ใช้เบราว์เซอร์ที่เริ่มงาน หรือยกเลิกงานแล้วเริ่มใหม่');
          return;
        }
        if (await digest(file) !== expected) {
          setProblem('ไฟล์ไม่ตรงกับไฟล์ที่เริ่มอัปโหลด กรุณาเลือกไฟล์เดิม');
          return;
        }
      }
      await processJob(current, file);
    });
  }

  const busy = disabled || running;
  const pending = job && unfinished(job);
  const needsFile = job?.state === 'receiving' && job.accepted_bytes < job.payload_bytes;
  if (loading) return <p className="muted">กำลังค้นหางานอัปโหลดที่ค้างอยู่…</p>;
  return (
    <>
      {problem && <p role="alert" className="field-error">{problem}</p>}
      {job && pending ? (
        <section className="knowledge-card">
          <h2>{running ? 'กำลังดำเนินการ' : 'งานที่ยังไม่เสร็จ'} · {job.release_id}</h2>
          <p className="muted">ทำต่อได้ถึง {new Date(job.expires_at * 1000).toLocaleString('th-TH')}</p>
          {job.state === 'receiving' ? (
            <>
              <progress aria-label="ความคืบหน้าการส่งไฟล์" max={job.payload_bytes} value={job.accepted_bytes} />
              <p>ส่งแล้ว {job.accepted_bytes.toLocaleString()} / {job.payload_bytes.toLocaleString()} ไบต์</p>
            </>
          ) : <p>{job.state === 'verified' ? 'ตรวจผ่านแล้ว รอบันทึกร่าง' : 'ตรวจไฟล์ถึงขั้นที่ ' + job.checkpoint}</p>}
          {!running && needsFile && (
            <div className="field">
              <label htmlFor="resume-file">{file ? 'ไฟล์ที่เลือก · ' + file.name : 'เลือกไฟล์ JSON เดิมในเบราว์เซอร์ที่เริ่มงาน'}</label>
              <input id="resume-file" type="file" accept=".json,application/json" disabled={busy}
                onChange={event => setFile(event.target.files?.[0])} />
            </div>
          )}
          <div className="actions">
            {running ? (
              <button type="button" disabled={pausing} onClick={() => { stop.current = true; setPausing(true); }}>
                {pausing ? 'กำลังหยุดหลังจบขั้นนี้…' : 'พักงาน'}
              </button>
            ) : (
              <>
                <button type="button" disabled={busy || (needsFile && !file)} onClick={() => void resume(job)}>ทำต่อ</button>
                <button type="button" className="danger" disabled={busy} onClick={() => {
                  if (window.confirm('ยกเลิกงานอัปโหลด ' + job.release_id + ' และเริ่มใหม่หรือไม่?')) {
                    void execute(async () => processJob(await jobs.cancel(job.upload_id)));
                  }
                }}>ยกเลิกงาน</button>
              </>
            )}
          </div>
        </section>
      ) : (
        <>
          {job?.state === 'failed' && <div role="alert">ไฟล์ไม่ผ่านการตรวจ กรุณาแก้ไขแล้วเริ่มใหม่<Diagnostics issues={job.diagnostics} /></div>}
          {!existing && <button type="button" disabled={busy} aria-expanded={open} onClick={() => setOpen(!open)}>อัปโหลดชุดใหม่</button>}
          {(existing || open) && <section className="knowledge-card">
            {existing && <><h2>แทนที่ร่าง</h2><p className="muted">ข้อมูลที่แก้ต้องยืนยันใหม่</p></>}
            <UploadReleaseForm existingId={existing?.release_id} disabled={busy} releases={releases} onUpload={start} />
          </section>}
        </>
      )}
    </>
  );
}
