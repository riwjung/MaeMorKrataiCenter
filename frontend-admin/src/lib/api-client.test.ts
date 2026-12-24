import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createApiClient } from './api-client.ts';
import { ApiError } from './errors.ts';

interface Call {
  url: string;
  init: RequestInit;
}

function json(status: number, body: unknown): Response {
  return new Response(status === 204 ? null : JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

/** Fake fetch: replies from a queue keyed by "METHOD path", records every call. */
function fakeFetch(routes: Record<string, Array<() => Response>>) {
  const calls: Call[] = [];
  const fn = async (url: string, init: RequestInit = {}) => {
    calls.push({ url, init });
    const key = `${init.method ?? 'GET'} ${new URL(url).pathname}`;
    const queue = routes[key];
    const next = queue?.shift();
    if (!next) throw new Error(`unexpected call ${key}`);
    return next();
  };
  return { fn, calls };
}

const token = (t: string) => () => json(200, { access_token: t, token_type: 'Bearer', expires_in: 900, role: 'owner' });

test('login stores the token in memory and sends cookies only on auth calls', async () => {
  const f = fakeFetch({
    'POST /v1/auth/login': [token('a1')],
    'GET /v1/admin/cards': [() => json(200, [])],
  });
  const api = createApiClient({ baseUrl: 'http://api.test/', fetch: f.fn });
  await api.login('o@x.test', 'pw-123456789012');
  assert.equal(api.hasToken(), true);
  await api.request('GET', '/v1/admin/cards');
  assert.equal(f.calls[0]?.url, 'http://api.test/v1/auth/login');
  assert.equal(f.calls[0]?.init.credentials, 'include');
  const h = f.calls[1]?.init.headers as Record<string, string>;
  assert.equal(h.Authorization, 'Bearer a1');
  assert.equal(f.calls[1]?.init.credentials, 'omit');
});

test('a call without a token refreshes first with the CSRF header', async () => {
  const f = fakeFetch({
    'POST /v1/auth/refresh': [token('r1')],
    'GET /v1/me': [() => json(200, { id: 'u', email: 'o@x.test', role: 'owner', is_active: true })],
  });
  const api = createApiClient({ baseUrl: 'http://api.test', fetch: f.fn });
  const me = await api.me();
  assert.equal(me.email, 'o@x.test');
  const refreshHeaders = f.calls[0]?.init.headers as Record<string, string>;
  assert.equal(refreshHeaders['X-CSRF-Protection'], '1');
  assert.equal(f.calls[0]?.init.credentials, 'include');
  assert.equal((f.calls[1]?.init.headers as Record<string, string>).Authorization, 'Bearer r1');
});

test('a 401 refreshes once and retries once', async () => {
  const f = fakeFetch({
    'POST /v1/auth/login': [token('old')],
    'PUT /v1/admin/positions/past': [
      () => json(401, { request_id: 'q1', code: 'UNAUTHORIZED', message: 'expired' }),
      () => json(200, { key: 'past', label: 'อดีต', sort_order: 1 }),
    ],
    'POST /v1/auth/refresh': [token('new')],
  });
  const api = createApiClient({ baseUrl: 'http://api.test', fetch: f.fn });
  await api.login('o@x.test', 'pw-123456789012');
  const out = await api.request<{ label: string }>('PUT', '/v1/admin/positions/past', { key: 'past', label: 'อดีต', sort_order: 1 });
  assert.equal(out.label, 'อดีต');
  const retry = f.calls[3];
  assert.equal((retry?.init.headers as Record<string, string>).Authorization, 'Bearer new');
  assert.equal(retry?.init.body, JSON.stringify({ key: 'past', label: 'อดีต', sort_order: 1 }));
});

test('a release upload retries with the original JSON text and retains validation paths', async () => {
  const details = { diagnostics: [{ code: 'invalid_value', record: 'input/base_rows/0/score', field: 'score' }] };
  const f = fakeFetch({
    'POST /v1/auth/login': [token('old')],
    'PUT /v1/admin/knowledge/releases/example': [
      () => json(401, { request_id: 'r0', code: 'UNAUTHORIZED', message: 'expired' }),
      () => json(400, { request_id: 'r1', code: 'VALIDATION_FAILED', message: 'invalid', details }),
    ],
    'POST /v1/auth/refresh': [token('new')],
  });
  const api = createApiClient({ baseUrl: 'http://api.test', fetch: f.fn });
  await api.login('o@x.test', 'pw-123456789012');
  const payload = '  {"release_id":"example","label":"ทดสอบ"}\n';
  await assert.rejects(api.requestJsonText('PUT', '/v1/admin/knowledge/releases/example?revision=2', payload), (error) => {
    assert.ok(error instanceof ApiError);
    assert.equal(error.requestId, 'r1');
    assert.deepEqual(error.details, details);
    return true;
  });
  const uploads = f.calls.filter(({ init }) => init.method === 'PUT');
  assert.equal(uploads.length, 2);
  for (const call of uploads) {
    assert.equal(call.init.body, payload);
    assert.equal(new URL(call.url).search, '?revision=2');
  }
});

test('concurrent 401s share one refresh', async () => {
  let refreshes = 0;
  const f = fakeFetch({
    'POST /v1/auth/login': [token('old')],
    'GET /v1/admin/cards': [
      () => json(401, { request_id: 'a', code: 'UNAUTHORIZED', message: 'x' }),
      () => json(401, { request_id: 'b', code: 'UNAUTHORIZED', message: 'x' }),
      () => json(200, []),
      () => json(200, []),
    ],
    'POST /v1/auth/refresh': [
      () => {
        refreshes += 1;
        return token('new')();
      },
      () => {
        refreshes += 1;
        return token('new2')();
      },
    ],
  });
  const api = createApiClient({ baseUrl: 'http://api.test', fetch: f.fn });
  await api.login('o@x.test', 'pw-123456789012');
  await Promise.all([api.request('GET', '/v1/admin/cards'), api.request('GET', '/v1/admin/cards')]);
  assert.equal(refreshes, 1);
});

test('a failed refresh ends the session and surfaces the 401', async () => {
  let ended = 0;
  const f = fakeFetch({
    'POST /v1/auth/login': [token('old')],
    'GET /v1/admin/cards': [() => json(401, { request_id: 'z', code: 'UNAUTHORIZED', message: 'expired' })],
    'POST /v1/auth/refresh': [() => json(401, { request_id: 'y', code: 'UNAUTHORIZED', message: 'replayed' })],
  });
  const api = createApiClient({ baseUrl: 'http://api.test', fetch: f.fn, onSessionEnd: () => (ended += 1) });
  await api.login('o@x.test', 'pw-123456789012');
  await assert.rejects(api.request('GET', '/v1/admin/cards'), (e: unknown) => e instanceof ApiError && e.status === 401 && e.requestId === 'z');
  assert.equal(ended, 1);
  assert.equal(api.hasToken(), false);
});

test('204 resolves to undefined and errors carry code and request id', async () => {
  const f = fakeFetch({
    'POST /v1/auth/login': [token('t')],
    'DELETE /v1/admin/positions/x': [() => json(204, null)],
    'DELETE /v1/admin/love-statuses/single': [() => json(409, { request_id: 'r9', code: 'CONFLICT', message: 'texts exist' })],
  });
  const api = createApiClient({ baseUrl: 'http://api.test', fetch: f.fn });
  await api.login('o@x.test', 'pw-123456789012');
  assert.equal(await api.request('DELETE', '/v1/admin/positions/x'), undefined);
  await assert.rejects(
    api.request('DELETE', '/v1/admin/love-statuses/single'),
    (e: unknown) => e instanceof ApiError && e.code === 'CONFLICT' && e.requestId === 'r9' && e.status === 409,
  );
});

test('network failure becomes a NETWORK ApiError and logout always clears the token', async () => {
  const api = createApiClient({
    baseUrl: 'http://api.test',
    fetch: async (url) => {
      if (url.endsWith('/v1/auth/login')) return token('t')();
      throw new TypeError('Failed to fetch');
    },
  });
  await api.login('o@x.test', 'pw-123456789012');
  await assert.rejects(api.logout(), (e: unknown) => e instanceof ApiError && e.code === 'NETWORK');
  assert.equal(api.hasToken(), false);
});

test('lastRefreshError tells a rate limit apart from "not signed in"', async () => {
  const f = fakeFetch({
    'POST /v1/auth/refresh': [
      () => json(429, { request_id: 'rl', code: 'RATE_LIMITED', message: 'slow down' }),
      () => json(401, { request_id: 'no', code: 'UNAUTHORIZED', message: 'no cookie' }),
      token('ok'),
    ],
  });
  const api = createApiClient({ baseUrl: 'http://api.test', fetch: f.fn });
  assert.equal(await api.refresh(), false);
  assert.equal(api.lastRefreshError()?.code, 'RATE_LIMITED');
  assert.equal(await api.refresh(), false);
  assert.equal(api.lastRefreshError()?.status, 401);
  assert.equal(await api.refresh(), true);
  assert.equal(api.lastRefreshError(), null);
});
