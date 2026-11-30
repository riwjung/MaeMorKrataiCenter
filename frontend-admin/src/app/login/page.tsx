'use client';

import { useState } from 'react';
import { useAuth } from '@/components/auth.tsx';
import { environmentLabel } from '@/lib/config.ts';
import { thaiError } from '@/lib/errors.ts';

export default function LoginPage() {
  const { login, status, restoreProblem } = useAuth();
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await login(email, password);
      setPassword('');
    } catch (err) {
      setError(thaiError(err, 'login'));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form className="login" onSubmit={(e) => void submit(e)}>
      <h1>
        หลังบ้าน แม่หมอกระต่าย <span className={`env env-${environmentLabel().toLowerCase()}`}>{environmentLabel()}</span>
      </h1>
      {status === 'loading' ? <p className="muted">กำลังตรวจสอบการเข้าสู่ระบบเดิม…</p> : null}
      {restoreProblem ? <p className="notice">ตรวจการเข้าสู่ระบบเดิมไม่สำเร็จ: {thaiError(restoreProblem)}</p> : null}
      <label htmlFor="email">อีเมล</label>
      <input id="email" type="email" autoComplete="username" required value={email} onChange={(e) => setEmail(e.target.value)} />
      <label htmlFor="password">รหัสผ่าน</label>
      <input
        id="password"
        type="password"
        autoComplete="current-password"
        required
        value={password}
        onChange={(e) => setPassword(e.target.value)}
      />
      {error ? (
        <div className="error" role="alert">
          {error}
        </div>
      ) : null}
      <button type="submit" disabled={busy || status === 'loading'}>
        {busy ? 'กำลังเข้าสู่ระบบ…' : 'เข้าสู่ระบบ'}
      </button>
    </form>
  );
}
