'use client';

import Link from 'next/link';
import { usePathname } from 'next/navigation';
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { environmentLabel } from '@/lib/config.ts';
import { ApiError, thaiError } from '@/lib/errors.ts';
import { LOGIN_PATH, useAuth } from './auth.tsx';

const NAV = [
  { href: '/', label: 'ภาพรวม' },
  { href: '/practice/', label: 'ห้องฝึก' },
  { href: '/cards/', label: 'ไพ่' },
  { href: '/card-art/', label: 'ข้อมูลรูปไพ่' },
  { href: '/daily/', label: 'ไพ่รายวัน' },
  { href: '/reading-config/', label: 'ตั้งค่าการดูดวง' },
  { href: '/knowledge-releases/', label: 'คลังความรู้' },
];

/** Header, navigation and the auth gate: pages render only for a signed-in user. */
export function Shell({ children }: { children: ReactNode }) {
  const { status, me, logout } = useAuth();
  const pathname = usePathname();
  const env = environmentLabel();

  if (pathname === LOGIN_PATH) return <main className="login-main">{children}</main>;
  if (status !== 'authed') return <p className="center muted">กำลังตรวจสอบการเข้าสู่ระบบ…</p>;

  return (
    <>
      <header className="topbar">
        <div className="brand">
          แม่หมอกระต่าย <span className="muted">· หลังบ้าน</span>
          <span className={`env env-${env.toLowerCase()}`} title="ฐานข้อมูลที่กำลังแก้">
            {env}
          </span>
        </div>
        <nav>
          {NAV.map((item) => (
            <Link key={item.href} href={item.href} className={pathname === item.href ? 'active' : undefined}>
              {item.label}
            </Link>
          ))}
          {me?.role === 'owner' && (
            <>
              <Link href="/readings/" className={pathname === '/readings/' ? 'active' : undefined}>
                ที่มาคำทำนาย
              </Link>
              <Link href="/ai-quota/" className={pathname === '/ai-quota/' ? 'active' : undefined}>
                โควตา AI
              </Link>
            </>
          )}
        </nav>
        <div className="who">
          <span title={me?.role}>{me?.email}</span>
          <button type="button" className="ghost" onClick={() => void logout()}>
            ออกจากระบบ
          </button>
        </div>
      </header>
      <main className="content">{children}</main>
    </>
  );
}

export function ErrorBox({ error, onRetry }: { error: unknown; onRetry?: () => void }) {
  if (!error) return null;
  const requestId = error instanceof ApiError ? error.requestId : null;
  return (
    <div className="error" role="alert">
      <div>{thaiError(error)}</div>
      {requestId ? <div className="small muted">request_id: {requestId}</div> : null}
      {onRetry ? (
        <button type="button" className="ghost" onClick={onRetry}>
          ลองใหม่
        </button>
      ) : null}
    </div>
  );
}

export function Notice({ children }: { children: ReactNode }) {
  return <div className="notice">{children}</div>;
}

/** Load data once the component mounts; `reload` refetches (used after every write). */
export function useLoad<T>(loader: () => Promise<T>) {
  const [data, setData] = useState<T | undefined>(undefined);
  const [error, setError] = useState<unknown>(null);
  const loaderRef = useRef(loader);
  loaderRef.current = loader;

  const reload = useCallback(async () => {
    try {
      const next = await loaderRef.current();
      setData(next);
      setError(null);
    } catch (e) {
      setError(e);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  return { data, error, reload };
}

export function PageTitle({ children, note }: { children: ReactNode; note?: ReactNode }) {
  return (
    <div className="page-title">
      <h1>{children}</h1>
      {note ? <p className="muted">{note}</p> : null}
    </div>
  );
}
