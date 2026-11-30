'use client';

import { usePathname, useRouter } from 'next/navigation';
import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react';
import { adminApi, type AdminApi } from '@/lib/admin-api.ts';
import { createApiClient, type ApiClient } from '@/lib/api-client.ts';
import { API_URL } from '@/lib/config.ts';
import type { Me } from '@/lib/types.ts';

type Status = 'loading' | 'authed' | 'anon';

interface AuthState {
  status: Status;
  me: Me | null;
  /** Set when the session could not be checked (rate limit, network), not when there is simply no session. */
  restoreProblem: unknown;
  api: ApiClient;
  admin: AdminApi;
  login(email: string, password: string): Promise<void>;
  logout(): Promise<void>;
}

const AuthContext = createContext<AuthState | null>(null);

export const LOGIN_PATH = '/login/';

export function AuthProvider({ children }: { children: ReactNode }) {
  const router = useRouter();
  const pathname = usePathname();
  const [status, setStatus] = useState<Status>('loading');
  const [me, setMe] = useState<Me | null>(null);
  const [restoreProblem, setRestoreProblem] = useState<unknown>(null);

  const api = useMemo(
    () =>
      createApiClient({
        baseUrl: API_URL,
        onSessionEnd: () => {
          setMe(null);
          setStatus('anon');
        },
      }),
    [],
  );
  const admin = useMemo(() => adminApi(api), [api]);

  // Restore the session from the refresh cookie once, on first load.
  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        if (await api.refresh()) {
          const profile = await api.me();
          if (!cancelled) {
            setMe(profile);
            setStatus('authed');
          }
          return;
        }
      } catch {
        // fall through to anon
      }
      if (!cancelled) {
        const why = api.lastRefreshError();
        // 401 just means "not signed in"; anything else is worth telling the user.
        if (why && why.status !== 401) setRestoreProblem(why);
        setStatus('anon');
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [api]);

  // Route guard: anon users go to /login/, signed-in users leave it.
  useEffect(() => {
    if (status === 'anon' && pathname !== LOGIN_PATH) router.replace(LOGIN_PATH);
    if (status === 'authed' && pathname === LOGIN_PATH) router.replace('/');
  }, [status, pathname, router]);

  const login = useCallback(
    async (email: string, password: string) => {
      await api.login(email, password);
      setRestoreProblem(null);
      setMe(await api.me());
      setStatus('authed');
    },
    [api],
  );

  const logout = useCallback(async () => {
    try {
      await api.logout();
    } catch {
      // The token is cleared either way; the cookie expires on its own.
    }
    setMe(null);
    setStatus('anon');
  }, [api]);

  const value = useMemo<AuthState>(() => ({ status, me, restoreProblem, api, admin, login, logout }), [status, me, restoreProblem, api, admin, login, logout]);
  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthState {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error('useAuth outside AuthProvider');
  return ctx;
}
