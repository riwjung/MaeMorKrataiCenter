'use client';

import Link from 'next/link';
import { useRouter, useSearchParams } from 'next/navigation';
import { useEffect, useRef, useState } from 'react';
import { useAuth } from '@/components/auth.tsx';
import { Notice, PageTitle, useLoad } from '@/components/ui.tsx';
import { environmentLabel } from '@/lib/config.ts';
import {
  GEMINI_DRAFT_ID,
  RELEASE_ID,
  type ActiveRelease,
  type ReleaseList,
  type ReleaseState,
  type ReleaseView,
} from '@/lib/knowledge-api.ts';
import { ConfirmationForm, UploadReleaseForm } from './release-forms.tsx';
import { needsReleaseReload, ReadinessReport, ReleaseError } from './release-feedback.tsx';

const LIST_PATH = '/knowledge-releases/';
const detailPath = (id: string) => LIST_PATH + '?id=' + encodeURIComponent(id);

const STATE_LABEL: Record<ReleaseState, string> = {
  draft: 'ร่าง',
  in_review: 'อยู่ระหว่างตรวจ',
  published: 'เผยแพร่แล้ว',
};

type Action = () => Promise<string | void>;
type RunAction = (action: Action, refresh?: boolean) => Promise<void>;
type ReviewAction = 'delete' | 'publish' | 'rollback';

interface PendingAction {
  kind: ReviewAction;
  releaseId: string;
  revision: number;
  active: ActiveRelease;
}

const ACTION_LABEL: Record<ReviewAction, string> = {
  delete: 'ลบร่าง',
  publish: 'เผยแพร่ชุดนี้',
  rollback: 'กลับไปใช้ชุดนี้',
};

export function KnowledgeReleases() {
  const id = useSearchParams().get('id');
  if (id !== null && !RELEASE_ID.test(id)) {
    return (
      <>
        <PageTitle>คลังความรู้</PageTitle>
        <p role="alert">รหัสชุดความรู้ในลิงก์ไม่ถูกต้อง</p>
        <Link href={LIST_PATH}>กลับไปรายการชุดความรู้</Link>
      </>
    );
  }
  return <Workspace key={id ?? ''} id={id} />;
}

function Workspace({ id }: { id: string | null }) {
  const { admin, me } = useAuth();
  const knowledge = admin.knowledge;
  const router = useRouter();
  const { data, error, reload } = useLoad(async () => {
    const [list, release] = await Promise.all([knowledge.list(), id === null ? null : knowledge.get(id)]);
    return { list, release };
  });
  const inFlight = useRef(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<unknown>(null);
  const [notice, setNotice] = useState('');
  const [review, setReview] = useState<PendingAction | null>(null);
  const [showUpload, setShowUpload] = useState(false);

  const run: RunAction = async (action, refresh = true) => {
    if (inFlight.current) return;
    inFlight.current = true;
    setBusy(true);
    setProblem(null);
    setNotice('');
    try {
      const result = await action();
      if (refresh) await reload();
      if (result) setNotice(result);
    } catch (failure) {
      setProblem(failure);
    } finally {
      inFlight.current = false;
      setBusy(false);
    }
  };

  const reloadView = () => void run(reload, false);
  const stale = needsReleaseReload(problem);
  const blocked = busy || stale;
  const environment = environmentLabel();
  const isOwner = me?.role === 'owner';

  function applyReviewedAction(pending: PendingAction) {
    setReview(null);
    if (pending.kind === 'delete') {
      void run(async () => {
        await knowledge.remove(pending.releaseId, pending.revision);
        router.push(LIST_PATH);
      }, false);
      return;
    }
    if (!isOwner || (environment === 'PROD' && pending.releaseId === GEMINI_DRAFT_ID)) return;
    void run(async () => {
      if (pending.kind === 'publish') {
        await knowledge.publish(pending.releaseId, pending.revision, pending.active);
        return 'เผยแพร่แล้วและตั้งเป็นชุดที่ใช้งาน';
      }
      await knowledge.rollback(pending.releaseId, pending.active);
      return 'กลับไปใช้ชุดที่เลือกแล้ว';
    });
  }

  return (
    <div aria-busy={busy}>
      <PageTitle>คลังความรู้</PageTitle>
      {id !== null ? <p className="knowledge-back"><Link href={LIST_PATH}>กลับไปรายการชุดความรู้</Link></p> : null}
      {error ? <ReleaseError error={error} reload={reloadView} busy={busy} /> : null}
      {problem ? <ReleaseError error={problem} reload={stale ? reloadView : undefined} busy={busy} /> : null}
      {notice ? <p className="ok" role="status">{notice}</p> : null}
      {!error && !data ? <p className="muted">กำลังโหลด…</p> : null}
      {!error && data && !data.release ? (
        <>
          <div className="knowledge-list-head">
            <ActiveLabel active={data.list.active} />
            <button type="button" disabled={blocked} aria-expanded={showUpload} onClick={() => setShowUpload(!showUpload)}>
              อัปโหลดชุดใหม่
            </button>
          </div>
          {showUpload ? (
            <section className="knowledge-card">
              <UploadReleaseForm disabled={blocked} releases={data.list.releases}
                onUpload={(targetId, json, source) => run(async () => {
                  await knowledge.upload(targetId, json, { source });
                  router.push(detailPath(targetId));
                }, false)} />
            </section>
          ) : null}
          <ReleaseTable list={data.list} />
        </>
      ) : null}
      {!error && data?.release ? (
        <ReleaseDetail key={data.release.revision} release={data.release} list={data.list}
          isOwner={isOwner} environment={environment} blocked={blocked} run={run}
          reviewAction={(kind, release) => setReview({
            kind, releaseId: release.release_id, revision: release.revision, active: data.list.active,
          })} />
      ) : null}
      {review ? (
        <ActionDialog pending={review} environment={environment}
          close={() => setReview(null)} confirm={() => applyReviewedAction(review)} />
      ) : null}
    </div>
  );
}

function ActiveLabel({ active }: { active: ActiveRelease }) {
  return (
    <p className="knowledge-active">
      ชุดที่ใช้งาน: {active.release_id ? <Link href={detailPath(active.release_id)}>{active.release_id}</Link> : 'ยังไม่มี'}
    </p>
  );
}

function ReleaseTable({ list }: { list: ReleaseList }) {
  if (!list.releases.length) return <Notice>ยังไม่มีชุดความรู้ เริ่มได้จากการอัปโหลดไฟล์ JSON</Notice>;
  return (
    <div className="list table-wrap">
      <table className="knowledge-table">
        <thead><tr><th scope="col">รหัสชุดความรู้</th><th scope="col">สถานะ</th><th scope="col">ฉบับที่</th><th scope="col">การใช้งาน</th></tr></thead>
        <tbody>
          {list.releases.map((release) => (
            <tr key={release.release_id}>
              <td><Link href={detailPath(release.release_id)}>{release.release_id}</Link></td>
              <td>{STATE_LABEL[release.state]}</td>
              <td>{release.revision}</td>
              <td>{list.active.release_id === release.release_id ? <span className="env env-local">กำลังใช้งาน</span> : '—'}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

interface DetailProps {
  release: ReleaseView;
  list: ReleaseList;
  isOwner: boolean;
  environment: ReturnType<typeof environmentLabel>;
  blocked: boolean;
  run: RunAction;
  reviewAction: (kind: ReviewAction, release: ReleaseView) => void;
}

function ReleaseDetail({ release, list, isOwner, environment, blocked, run, reviewAction }: DetailProps) {
  const { admin } = useAuth();
  const knowledge = admin.knowledge;
  const id = release.release_id;
  const gemini = id === GEMINI_DRAFT_ID;
  const canActivate = isOwner && !(gemini && environment === 'PROD');
  const isDraft = release.state === 'draft';
  const isInReview = release.state === 'in_review';
  const active = list.active.release_id === id;

  return (
    <>
      <section className="knowledge-card" aria-labelledby="release-title">
        <div className="knowledge-list-head">
          <div>
            <h2 id="release-title">{id}</h2>
            <p className="muted">ฉบับที่ {release.revision} · {STATE_LABEL[release.state]} {active ? '· กำลังใช้งาน' : ''}</p>
          </div>
          <button type="button" className="ghost" disabled={blocked} onClick={() => void run(async () => {
            const { release: content } = await knowledge.content(id);
            saveRelease(id, content);
            return 'ดาวน์โหลดไฟล์ JSON แล้ว';
          }, false)}>ดาวน์โหลด JSON</button>
        </div>
        {gemini ? (
          <Notice>
            ร่างจาก Gemini · ยังรอแม่หมอตรวจ เจ้าของยืนยันแทนได้ในเครื่องและ staging ตาม D59
            การใช้งานจริงต้องอนุมัติแยก
          </Notice>
        ) : null}
        <ActiveLabel active={list.active} />
        <h2>ความพร้อมก่อนเผยแพร่</h2>
        <ReadinessReport report={release.readiness} />

        <div className="actions">
          {isDraft || isInReview ? (
            <button type="button" disabled={blocked} onClick={() => void run(async () => {
              await knowledge.transition(id, isDraft ? 'submit' : 'reopen', release.revision);
              return isDraft ? 'ส่งตรวจแล้ว' : 'เปิดเป็นร่างอีกครั้งแล้ว';
            })}>{isDraft ? 'ส่งตรวจ' : 'เปิดเป็นร่างอีกครั้ง'}</button>
          ) : null}
          {isDraft ? <button type="button" className="danger" disabled={blocked} onClick={() => reviewAction('delete', release)}>ลบร่าง</button> : null}
          {canActivate && isInReview ? (
            <button type="button" disabled={blocked} onClick={() => reviewAction('publish', release)}>เผยแพร่ชุดนี้</button>
          ) : null}
          {canActivate && release.state === 'published' && !active ? (
            <button type="button" disabled={blocked} onClick={() => reviewAction('rollback', release)}>กลับไปใช้ชุดนี้</button>
          ) : null}
        </div>
      </section>

      {isDraft ? (
        <section className="knowledge-card" aria-labelledby="replace-title">
          <h2 id="replace-title">แทนที่ร่าง</h2>
          <p className="muted">ข้อมูลที่แก้ต้องยืนยันใหม่</p>
          <UploadReleaseForm existingId={id} disabled={blocked} releases={list.releases}
            onUpload={(targetId, json) => run(async () => {
              await knowledge.upload(targetId, json, { revision: release.revision });
              return 'บันทึกร่างฉบับใหม่แล้ว';
            })} />
        </section>
      ) : null}
      {isInReview ? (
        <section className="knowledge-card">
          <ConfirmationForm revision={release.revision} readiness={release.readiness} disabled={blocked}
            allowGeminiRef={gemini && isOwner && environment !== 'PROD'}
            onConfirm={(input) => run(async () => {
              const result = await knowledge.confirm(id, input);
              return 'บันทึกการยืนยันแล้ว (' + result.confirmed + ' ช่อง)';
            })} />
        </section>
      ) : null}
    </>
  );
}

function saveRelease(id: string, content: Record<string, unknown>) {
  const url = URL.createObjectURL(new Blob([JSON.stringify(content)], { type: 'application/json' }));
  const link = document.createElement('a');
  link.href = url;
  link.download = id + '.json';
  document.body.appendChild(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function ActionDialog({ pending, environment, close, confirm }: {
  pending: PendingAction;
  environment: string;
  close: () => void;
  confirm: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    return () => element?.close();
  }, []);

  const deleting = pending.kind === 'delete';
  return (
    <dialog ref={dialog} className="knowledge-dialog" aria-labelledby="action-title" onCancel={(event) => {
      event.preventDefault();
      close();
    }}>
      <h2 id="action-title">{ACTION_LABEL[pending.kind]}</h2>
      <p>ชุดที่เลือก: <strong>{pending.releaseId}</strong> · ฉบับที่ {pending.revision}</p>
      {deleting ? <p>ร่างและหลักฐานยืนยันของร่างนี้จะถูกลบ</p> : (
        <>
          <p>สภาพแวดล้อม: <strong>{environment}</strong></p>
          <p>ชุดที่ใช้งานตอนนี้: <strong>{pending.active.release_id ?? 'ยังไม่มี'}</strong></p>
        </>
      )}
      <div className="actions">
        <button type="button" className="ghost" autoFocus onClick={close}>ยกเลิก</button>
        <button type="button" className={deleting ? 'danger' : undefined} onClick={confirm}>ยืนยัน{ACTION_LABEL[pending.kind]}</button>
      </div>
    </dialog>
  );
}
