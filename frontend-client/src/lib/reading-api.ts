import {apiBaseFor} from './master-data';
import type {Category} from './reading-config';

export type Intent = 'direction' | 'clarify' | 'commitment' | 'breakup' | 'reconcile' | 'contact' | 'feelings' | 'outcome';
export type Pair = {category: Category; question_type: Intent};
export type Selection = Pair & {relationship_status: string | null};
export type Options = {
  release_generation: number;
  supported_pairs: Pair[];
  relationship_statuses: {key: string; label: string}[];
  suggestions: {id: string; text: string; pair: Pair}[];
};
export type Grant = {intake_id: string; bearer: string; expires_at: number};
export type Confirm = {intake_id: string; release_generation: number; selection: Selection};
export type Intake = {
  summary_proof?: string;
  action: 'proceed' | 'select_again' | 'revise' | 'stop';
  reason: string; message: string; options: Options | null; recommendation: Pair | null; confirmation: Grant | null;
};
export type Correction = {action: 'select_again' | 'reconfirm' | 'rescreen'; reason: string; options: Options | null};
export type Position = 'past' | 'present' | 'future' | 'expansion';
export type DrawnCard = {position: Position; card_key: string; display_name: string};
export type StageText = {status: 'answered' | 'needs_owner'; text_th: string[]};
export type Saved = {
  id: string; release_id: string; selection: Selection; started_at: number; expires_at: number;
  baseline: {cards: DrawnCard[]; result: StageText};
  expansion: {card: DrawnCard; result: StageText; advice_target: Exclude<Position, 'expansion'> | null} | null;
};

export const categoryLabel = {love:'ความรัก', work:'การงาน', money:'การเงิน', life:'ภาพรวมชีวิต'};
export const intentLabel: Record<Intent, string> = {
  direction:'ทิศทาง', clarify:'ขอความชัดเจน', commitment:'ความจริงจัง', breakup:'การเลิกรา',
  reconcile:'การคืนดี', contact:'การติดต่อ', feelings:'ความรู้สึก', outcome:'ผลลัพธ์',
};
export const positionLabel = {past:'อดีต', present:'ปัจจุบัน', future:'อนาคต', expansion:'ไพ่ขยาย'};

export function localHost() {
  return ['localhost', '127.0.0.1'].includes(window.location.hostname);
}
export function readingBase() {
  return base();
}
function base() {
  return process.env.NEXT_PUBLIC_READING_API || apiBaseFor(window.location.hostname) || (localHost() ? 'http://127.0.0.1:8788' : null);
}
export class ReadingError extends Error {
  constructor(readonly status: number, readonly correction?: Correction) {
    super(({
      0:'ยังเชื่อมต่อบริการอ่านไพ่ไม่ได้ กรุณาลองใหม่', 400:'กรุณาตรวจคำตอบแล้วลองอีกครั้ง',
      403:'ยืนยันสิทธิ์ไม่สำเร็จ กรุณาตรวจสอบการยืนยันตัวตน', 404:'ไม่พบรายการนี้หรือสิทธิ์หมดอายุแล้ว',
      409:'ดำเนินการต่อจากผลอ่านนี้ไม่ได้', 429:'ส่งคำขอบ่อยเกินไป กรุณารอสักครู่แล้วลองใหม่',
    } as Record<number,string>)[status] ?? 'บริการอ่านไพ่ยังไม่พร้อม กรุณาลองใหม่');
  }
}
async function request<T>(path: string, method = 'GET', body?: unknown, bearer?: string, proof?: string): Promise<T> {
  const origin = base();
  if (!origin) throw new ReadingError(0);
  const headers: Record<string,string> = {};
  if (body !== undefined) headers['Content-Type'] = 'application/json';
  if (bearer) headers.Authorization = 'Bearer ' + bearer;
  if (proof) headers['CF-Turnstile-Response'] = proof;
  const timer = new AbortController();
  const timeout = setTimeout(() => timer.abort(), 30000);
  try {
    const res = await fetch(origin.replace(/\/+$/, '') + '/v1/' + path, {
      method, headers, body: JSON.stringify(body), credentials: 'omit', cache:'no-store', redirect:'error', signal: timer.signal,
    });
    if (!res.ok) {
      const detail = res.status === 409 ? await res.json().catch(() => null) : null;
      throw new ReadingError(res.status, detail && ['select_again','rescreen','reconfirm'].includes(detail.action) ? detail : undefined);
    }
    return res.status === 204 ? undefined as T : await res.json();
  } catch (e) {
    throw e instanceof ReadingError ? e : new ReadingError(0);
  } finally { clearTimeout(timeout); }
}
const readingPath = (id: string) => 'readings/' + encodeURIComponent(id);
export const readingApi = {
  options: () => request<Options>('reading-options'),
  intake: (source: {question_text: string} | {suggestion_id: string}, proof: string) =>
    request<Intake>('readings/intake', 'POST', source, undefined, proof),
  confirm: (command: Confirm, bearer: string) => request<Saved>('readings', 'POST', command, bearer),
  get: (id: string, bearer: string) => request<Saved>(readingPath(id), 'GET', undefined, bearer),
  expand: (id: string, bearer: string) => request<Saved>(readingPath(id) + '/expansion', 'POST', undefined, bearer),
  delete: (id: string, bearer: string) => request<void>(readingPath(id), 'DELETE', undefined, bearer),
};
