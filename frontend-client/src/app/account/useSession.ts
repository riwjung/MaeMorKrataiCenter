'use client';
import { useCallback, useEffect, useRef, useState } from 'react';
import { accounts, failure, type Session } from '../../lib/member-api';

export function useSession() {
  const [session, set] = useState<Session>();
  const [error, report] = useState('');
  const version = useRef(0);
  const refresh = useCallback(async () => {
    const ticket = ++version.current;
    report('');
    try {
      const next = await accounts.session();
      if (ticket === version.current) set(next);
    } catch (e) {
      if (ticket === version.current) {
        set(undefined);
        report(failure(e).message);
      }
    }
  }, []);
  useEffect(() => {
    const forget = () => {
      ++version.current;
      set(undefined);
    };
    const visible = () => {
      if (document.hidden) forget();
      else void refresh();
    };
    const channel = typeof BroadcastChannel === 'function' ? new BroadcastChannel('mmk-account') : null;
    if (channel)
      channel.onmessage = () => {
        forget();
        if (!document.hidden) void refresh();
      };
    const restore = (e: PageTransitionEvent) => {
      if (e.persisted) void refresh();
    };
    window.addEventListener('pagehide', forget);
    window.addEventListener('pageshow', restore);
    document.addEventListener('visibilitychange', visible);
    window.addEventListener('focus', refresh);
    void refresh();
    return () => {
      ++version.current;
      channel?.close();
      window.removeEventListener('pagehide', forget);
      window.removeEventListener('pageshow', restore);
      document.removeEventListener('visibilitychange', visible);
      window.removeEventListener('focus', refresh);
    };
  }, [refresh]);
  return { session, error, refresh };
}
export function notifyLogout() {
  if (typeof BroadcastChannel === 'function') {
    const channel = new BroadcastChannel('mmk-account');
    channel.postMessage('logout');
    channel.close();
  }
}
