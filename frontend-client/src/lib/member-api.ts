import type { Saved, Pair } from './reading-api';

export type Provider = 'line' | 'google';
export const providerName = { line: 'LINE', google: 'Google' };
export type Member = { id: string; display_name: string; provider: Provider };
export type Session = { providers: Provider[]; member: Member | null };
export type Item = Pair & { id: string; started_at: number; expires_at: number; expanded: boolean };
type History = { items: Item[]; next_cursor: string | null };

export class MemberError extends Error {
  constructor(readonly status: number) {
    super(
      (
        {
          401: 'กรุณาเข้าสู่ระบบอีกครั้ง',
          403: 'บัญชีเปลี่ยนไป กรุณาตรวจสอบบัญชีก่อนลองใหม่',
          404: 'ไม่พบผลอ่านนี้ อาจถูกลบหรือหมดอายุแล้ว',
          429: 'ส่งคำขอบ่อยเกินไป กรุณารอสักครู่แล้วลองใหม่',
        } as Record<number, string>
      )[status] ?? 'ยังเชื่อมต่อระบบสมาชิกไม่ได้ ลองอีกครั้งได้เลยค่ะ',
    );
  }
}
export function failure(e: unknown) {
  return e instanceof MemberError ? e : new MemberError(0);
}
async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const abort = new AbortController();
  const timeout = setTimeout(() => abort.abort(), 15000);
  try {
    const res = await fetch('/v1/member/' + path, {
      ...init,
      mode: 'same-origin',
      credentials: 'same-origin',
      cache: 'no-store',
      redirect: 'error',
      referrerPolicy: 'strict-origin',
      signal: abort.signal,
    });
    if (!res.ok) throw new MemberError(res.status);
    if (res.status === 204) return undefined as T;
    return await res.json();
  } catch (e) {
    throw failure(e);
  } finally {
    clearTimeout(timeout);
  }
}

const itemPath = (id: string) => 'history/' + encodeURIComponent(id);
export const accounts = {
  session: () => request<Session>('session'),
  logout: () => request<void>('logout', { method: 'POST' }),
  list: (cursor?: string) =>
    request<History>(cursor ? 'history?cursor=' + encodeURIComponent(cursor) : 'history'),
  read: (id: string) => request<Saved>(itemPath(id)),
  remove: (id: string) => request<void>(itemPath(id), { method: 'DELETE' }),
  save: (id: string, proof: string, memberId: string) =>
    request<void>(itemPath(id), {
      method: 'POST',
      headers: { Authorization: 'Bearer ' + proof, 'Content-Type': 'application/json' },
      body: JSON.stringify({ member_id: memberId }),
    }),
};
