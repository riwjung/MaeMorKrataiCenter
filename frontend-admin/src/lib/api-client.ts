// HTTP client for the admin API.
// - The access token lives only in this closure (memory), never in browser storage.
// - The refresh token is the HttpOnly cookie set by the API (Path=/v1/auth); only the auth
//   calls send cookies (`credentials: "include"`).
// - A 401 triggers one refresh (shared by concurrent calls) and one retry.

import { ApiError } from './errors.ts';
import type { ErrorEnvelope, Me, TokenResponse } from './types.ts';

type FetchLike = (input: string, init?: RequestInit) => Promise<Response>;

export interface ApiClientOptions {
  baseUrl: string;
  fetch?: FetchLike;
  /** Called once when the session cannot be restored (refresh failed after a 401). */
  onSessionEnd?: () => void;
}

export type Method = 'GET' | 'POST' | 'PUT' | 'DELETE';

export interface ApiClient {
  login(email: string, password: string): Promise<TokenResponse>;
  logout(): Promise<void>;
  /** Try to get a new access token from the refresh cookie. */
  refresh(): Promise<boolean>;
  me(): Promise<Me>;
  request<T>(method: Method, path: string, body?: unknown): Promise<T>;
  requestJsonText<T>(method: 'PUT', path: string, json: string): Promise<T>;
  putBytes<T>(path: string, body: Blob): Promise<T>;
  hasToken(): boolean;
  /** Why the last refresh failed (null after a success or before any refresh). */
  lastRefreshError(): ApiError | null;
}

const CSRF_HEADER = { 'X-CSRF-Protection': '1' } as const;

async function readError(res: Response): Promise<ApiError> {
  let envelope: Partial<ErrorEnvelope> = {};
  try {
    envelope = (await res.json()) as Partial<ErrorEnvelope>;
  } catch {
    // Non-JSON error body (for example a platform error page).
  }
  return new ApiError(
    res.status,
    typeof envelope.code === 'string' ? envelope.code : `HTTP_${res.status}`,
    typeof envelope.message === 'string' ? envelope.message : res.statusText,
    typeof envelope.request_id === 'string' ? envelope.request_id : res.headers.get('x-request-id'),
    envelope.details,
  );
}

export function createApiClient(options: ApiClientOptions): ApiClient {
  const base = options.baseUrl.replace(/\/+$/, '');
  const doFetch: FetchLike = options.fetch ?? ((input, init) => fetch(input, init));
  let token: string | null = null;
  let refreshing: Promise<boolean> | null = null;
  let refreshError: ApiError | null = null;

  async function send(path: string, init: RequestInit): Promise<Response> {
    try {
      return await doFetch(`${base}${path}`, init);
    } catch {
      throw new ApiError(0, 'NETWORK', 'network error', null);
    }
  }

  function refresh(): Promise<boolean> {
    if (!refreshing) {
      refreshing = (async () => {
        try {
          const res = await send('/v1/auth/refresh', { method: 'POST', credentials: 'include', headers: CSRF_HEADER });
          if (!res.ok) {
            token = null;
            refreshError = await readError(res);
            return false;
          }
          token = ((await res.json()) as TokenResponse).access_token;
          refreshError = null;
          return true;
        } catch (e) {
          token = null;
          refreshError = e instanceof ApiError ? e : new ApiError(0, 'NETWORK', 'network error', null);
          return false;
        } finally {
          refreshing = null;
        }
      })();
    }
    return refreshing;
  }

  async function authed(method: Method, path: string, body: string | Blob | undefined, allowRetry: boolean): Promise<Response> {
    if (token === null && allowRetry) await refresh();
    const headers: Record<string, string> = {};
    if (token !== null) headers.Authorization = `Bearer ${token}`;
    if (body !== undefined) headers['Content-Type'] = typeof body === 'string' ? 'application/json' : 'application/octet-stream';
    const res = await send(path, {
      method,
      headers,
      credentials: 'omit',
      body,
    });
    if (res.status === 401 && allowRetry) {
      if (await refresh()) return authed(method, path, body, false);
      options.onSessionEnd?.();
    }
    return res;
  }

  async function requestBody<T>(method: Method, path: string, body?: string | Blob): Promise<T> {
    const res = await authed(method, path, body, true);
    if (!res.ok) throw await readError(res);
    if (res.status === 204) return undefined as T;
    return (await res.json()) as T;
  }

  return {
    async login(email, password) {
      const res = await send('/v1/auth/login', {
        method: 'POST',
        credentials: 'include',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ email, password }),
      });
      if (!res.ok) throw await readError(res);
      const tokens = (await res.json()) as TokenResponse;
      token = tokens.access_token;
      return tokens;
    },
    async logout() {
      try {
        await send('/v1/auth/logout', { method: 'POST', credentials: 'include', headers: CSRF_HEADER });
      } finally {
        token = null;
      }
    },
    refresh,
    me: () => requestBody<Me>('GET', '/v1/me'),
    request: (method, path, body) => requestBody(method, path, body === undefined ? undefined : JSON.stringify(body)),
    requestJsonText: requestBody,
    putBytes: (path, body) => requestBody('PUT', path, body),
    hasToken: () => token !== null,
    lastRefreshError: () => refreshError,
  };
}
