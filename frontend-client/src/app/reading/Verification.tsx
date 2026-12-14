'use client';

import {useEffect, useRef, useState} from 'react';
import {localHost} from '../../lib/reading-api';

type Widget = {
  render: (element: HTMLElement, options: Record<string, unknown>) => string;
  remove: (id: string) => void;
};
declare global { interface Window { turnstile?: Widget } }

let script: Promise<Widget> | undefined;
function loadWidget() {
  if (window.turnstile) return Promise.resolve(window.turnstile);
  script ??= new Promise<Widget>((resolve, reject) => {
    const element = document.createElement('script');
    element.src = 'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit';
    element.async = true;
    const fail = () => { element.remove(); reject(new Error('widget unavailable')); };
    element.onerror = fail;
    element.onload = () => window.turnstile ? resolve(window.turnstile) : fail();
    document.head.append(element);
  }).catch(error => { script = undefined; throw error; });
  return script;
}

export function Verification({onToken}: {onToken: (token: string) => void}) {
  const host = useRef<HTMLDivElement>(null);
  const [error, setError] = useState(false);
  const [attempt, retry] = useState(0);
  useEffect(() => {
    const key = process.env.NEXT_PUBLIC_TURNSTILE_SITE_KEY || (localHost() ? '1x00000000000000000000AA' : '');
    let mounted = true;
    let id: string | undefined;
    const fail = () => { if (mounted) { onToken(''); setError(true); } };
    if (!key) { fail(); return; }
    void loadWidget().then(widget => {
      if (!mounted || !host.current) return;
      id = widget.render(host.current, {
        sitekey: key, language: 'th', size: 'flexible',
        callback: (token: string) => { if (mounted) { setError(false); onToken(token); } },
        'expired-callback': () => { if (mounted) onToken(''); },
        'error-callback': fail, 'timeout-callback': fail,
      });
    }).catch(fail);
    return () => { mounted = false; if (id !== undefined) window.turnstile?.remove(id); };
  }, [attempt, onToken]);
  return <><div ref={host} aria-label="ยืนยันก่อนส่งคำถาม" />
    {error && <p role="alert">โหลดการยืนยันไม่สำเร็จ <button type="button" className="ritual-back" onClick={() => { setError(false); retry(n => n + 1); }}>ลองยืนยันใหม่</button></p>}</>;
}
