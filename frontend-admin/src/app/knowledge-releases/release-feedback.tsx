import { useState } from 'react';
import { ApiError, thaiError } from '@/lib/errors.ts';
import type { Diagnostic, Readiness } from '@/lib/knowledge-api.ts';

const ISSUE_LABEL: Record<string, string> = {
  invalid_value: 'ค่าไม่ถูกต้อง',
  duplicate_key: 'รหัสซ้ำ',
  invalid_reference: 'ไม่พบข้อมูลที่อ้างถึง',
  missing: 'ข้อมูลขาด',
  unconfirmed: 'รอยืนยัน',
};

function asObject(value: unknown): Record<string, unknown> | undefined {
  if (value && typeof value === 'object' && !Array.isArray(value)) return value as Record<string, unknown>;
}

function readDiagnostics(value: unknown): Diagnostic[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item: unknown) => {
    const issue = asObject(item);
    if (typeof issue?.code !== 'string' || typeof issue.record !== 'string' || typeof issue.field !== 'string') return [];
    return [{ code: issue.code, record: issue.record, field: issue.field }];
  });
}

function readReadiness(value: unknown): Readiness | undefined {
  const report = asObject(value);
  if (typeof report?.complete !== 'number' || typeof report.missing !== 'number' || typeof report.unconfirmed !== 'number') return;
  return { complete: report.complete, missing: report.missing, unconfirmed: report.unconfirmed, issues: readDiagnostics(report.issues) };
}

export function ReadinessReport({ report }: { report: Readiness }) {
  return (
    <>
      <dl className="knowledge-counts">
        <div><dt>ครบแล้ว</dt><dd>{report.complete}</dd></div>
        <div><dt>ข้อมูลขาด</dt><dd>{report.missing}</dd></div>
        <div><dt>รอยืนยัน</dt><dd>{report.unconfirmed}</dd></div>
      </dl>
      <Diagnostics issues={report.issues} />
    </>
  );
}

export function Diagnostics({ issues }: { issues: Diagnostic[] }) {
  const [limit, setLimit] = useState(30);
  if (issues.length === 0) return null;
  return (
    <div>
      <ul className="knowledge-issues">
        {issues.slice(0, limit).map((issue, index) => (
          <li key={index}>
            {ISSUE_LABEL[issue.code] ?? issue.code} <code>{issue.record}</code>
            {issue.field && issue.field !== issue.record ? <> · <code>{issue.field}</code></> : null}
          </li>
        ))}
      </ul>
      {limit < issues.length ? (
        <button type="button" className="ghost" onClick={() => setLimit(limit + 30)}>
          แสดงเพิ่ม ({limit} / {issues.length})
        </button>
      ) : null}
    </div>
  );
}

export function needsReleaseReload(error: unknown): boolean {
  return error instanceof ApiError && error.status === 409 && error.code === 'CONFLICT';
}

function explain(error: unknown): string {
  if (error instanceof ApiError) {
    if (error.code === 'RELEASE_NOT_READY') return 'ชุดความรู้นี้ยังเผยแพร่ไม่ได้ ตรวจรายการที่ขาดหรือรอยืนยันด้านล่าง';
    if (error.code === 'PAYLOAD_TOO_LARGE') return 'ไฟล์ใหญ่เกินขนาดที่ API รับได้';
    if (needsReleaseReload(error)) return 'ข้อมูลอาจเปลี่ยนระหว่างที่เปิดหน้านี้ โหลดข้อมูลล่าสุดและตรวจอีกครั้งก่อนส่ง';
    if (error.code === 'VALIDATION_FAILED') return 'ข้อมูลไม่ผ่านการตรวจ กรุณาตรวจรหัสชุดความรู้และข้อมูลที่ส่ง';
  }
  return thaiError(error);
}

export function ReleaseError({ error, reload, busy }: { error: unknown; reload?: () => void; busy?: boolean }) {
  const detail = asObject(error instanceof ApiError ? error.details : undefined);
  const report = readReadiness(detail?.readiness);
  const active = asObject(detail?.active);
  const issues = readDiagnostics(detail?.diagnostics);
  return (
    <section className="error" role="alert">
      <div>{explain(error)}</div>
      {typeof detail?.current_revision === 'number' ? <div>ฉบับล่าสุด: {detail.current_revision}</div> : null}
      {typeof active?.release_id === 'string' || active?.release_id === null ? (
        <div>ชุดที่ใช้งานล่าสุด: {active.release_id ?? 'ยังไม่มี'}</div>
      ) : null}
      {report ? <ReadinessReport report={report} /> : <Diagnostics issues={issues} />}
      {error instanceof ApiError && error.requestId ? <div className="small muted">request_id: {error.requestId}</div> : null}
      {reload ? <button type="button" className="ghost" disabled={busy} onClick={reload}>โหลดข้อมูลล่าสุด</button> : null}
    </section>
  );
}
