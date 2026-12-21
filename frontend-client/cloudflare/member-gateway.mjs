// The binding targets the client Worker's private Members entrypoint.
function problem(status) {
  return Response.json({
    request_id: crypto.randomUUID(),
    code: status === 404 ? 'NOT_FOUND' : 'UNAVAILABLE',
    message: 'Member request failed',
  }, {
    status,
    headers: {
      'Cache-Control': 'private, no-store',
      'X-Content-Type-Options': 'nosniff',
      'Referrer-Policy': 'no-referrer',
    },
  });
}

const paths = {
  GET: /^\/v1\/member\/(?:session|callback\/(?:line|google)|history(?:\/[\w-]{22})?)$/,
  POST: /^\/v1\/member\/(?:login\/(?:line|google)|logout|history\/[\w-]{22})$/,
  DELETE: /^\/v1\/member\/history\/[\w-]{22}$/,
};

export async function memberGateway(request, env) {
  if (!paths[request.method]?.test(new URL(request.url).pathname)) return problem(404);
  if (!env.MEMBER_SERVICE) return problem(503);

  const headers = new Headers();
  for (const key of ['origin', 'content-type', 'cf-connecting-ip', 'sec-fetch-site']) {
    const value = request.headers.get(key);
    if (value) headers.set(key, value);
  }
  if (request.method === 'POST' && new URL(request.url).pathname.startsWith('/v1/member/history/')) {
    const proof = request.headers.get('authorization');
    if (proof) headers.set('authorization', proof);
  }
  const cookies = (request.headers.get('cookie') ?? '').split(';').map(c => c.trim())
    .filter(c => /^__Host-mmk-(session|flow)=/.test(c));
  if (cookies.length) headers.set('cookie', cookies.join('; '));
  try {
    return await env.MEMBER_SERVICE.fetch(new Request(request.url, {
      method: request.method, headers, body: request.body, redirect: 'manual', duplex: 'half',
    }));
  } catch {
    return problem(503);
  }
}
