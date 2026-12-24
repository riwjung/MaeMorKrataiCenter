# Register a private service entrypoint

Run these blocks in backend. Confirm the initial test fails with the missing gateway module. The second block must pass.

```sh
mkdir -p client/members
cat > client/members/gateway.test.mjs <<'JS'
import test from 'node:test';
import assert from 'node:assert/strict';
import {route} from './gateway.mjs';
const origin='https://site.test';
const env={MEMBER_ORIGIN:origin,PUBLIC_RATE_LIMITER:{limit:async()=>({success:true})}};
const call=(path,options={},bindings=env)=>route(new Request(origin+'/v1/member/'+path,options),bindings);
test('reject foreign origins, invalid paths, oversize requests and throttle before accessing D1',async()=>{
 const post={method:'POST',headers:{origin}};
 for(const [response,expected] of [
   [await call('logout',{method:'POST'}),403],
   [await call('login/google',{method:'POST',headers:{origin:'https://other.test'}}),403],
   [await call('session',{}, {...env,MEMBER_ORIGIN:'https://other.test'}),403],
   [await call('history/unknown'),404],
   [await call('history/'+'r'.repeat(22),{...post,body:'a'.repeat(1025)}),413],
   [await call('session',{}, {...env,PUBLIC_RATE_LIMITER:{limit:async()=>({success:false})}}),429],
 ]) {
  assert.equal(response.status,expected);
  assert.match(response.headers.get('cache-control'),/no-store/);
 }
});
JS
if red=$(node --test client/members/gateway.test.mjs 2>&1); then exit 1; fi
printf "%s" "$red" | grep ERR_MODULE_NOT_FOUND
```

```sh
cat > client/members/gateway.mjs <<'JS'
import {identity,current} from './identity.mjs';
import {history} from './history.mjs';

function fail(status) {
  return Response.json({code:'MEMBER_REQUEST_FAILED'},{status});
}

async function handle(req,env) {
  const url=new URL(req.url);
  const origin=env.MEMBER_ORIGIN;
  if(!origin || url.origin!==origin || req.headers.get('sec-fetch-site')==='cross-site'&&!url.pathname.startsWith('/v1/member/callback/'))return fail(403);
  if(req.method!=='GET' && req.headers.get('origin')!==origin)return fail(403);
  if(!url.pathname.startsWith('/v1/member/')||url.search.length>8192)return fail(404);
  const path=url.pathname.slice('/v1/member'.length);
  const key = req.headers.get('CF-Connecting-IP') || 'unknown';
  const {success}=await env.PUBLIC_RATE_LIMITER.limit({key:'members:'+key});
  if(!success)return fail(429);
  const login=/^\/login\/(line|google)$/.test(path);
  const callback=/^\/callback\/(line|google)$/.test(path);
  const item=/^\/history\/[A-Za-z0-9_-]{22}$/.test(path);
  const privatePath=item||path==='/history';
  const permitted=req.method==='GET'&&(callback||path==='/session'||privatePath)
    ||req.method==='POST'&&(login||path==='/logout'||item)
    ||req.method==='DELETE'&&item;
  if(!permitted)return fail(404);
  if(req.body){
    const reader=req.body.getReader();
    let size=0;
    const chunks=[];
    for(;;){
      const {done,value}=await reader.read();
      if(done)break;
      size+=value.byteLength;
      if(size>1024){void reader.cancel();return fail(413)}
      chunks.push(value);
    }
    req=new Request(req.url,{method:req.method,headers:req.headers,body:new Blob(chunks)});
  }
  if(!privatePath)return identity(req,env,path);
  const member=await current(req,env);
  if(!member)return fail(401);
  return history(req,env,path,member);
}

export async function route(request,env) {
  let response;
  try{response=await handle(request,env)}
  catch{response=fail(503)}
  const out=new Response(response.body,response);
  out.headers.set('Cache-Control','private, no-store');
  out.headers.set('Referrer-Policy','no-referrer');
  out.headers.set('X-Content-Type-Options','nosniff');
  out.headers.set('Content-Security-Policy',"default-src 'none'; frame-ancestors 'none'");
  if(out.status>=400||request.method!=='GET'||new URL(request.url).pathname.includes('/callback/')){
    console.info('member',request.method,out.status);
  }
  return out;
}
JS
cat > client/members/entry.mjs <<'JS'
import {WorkerEntrypoint} from 'cloudflare:workers';
import {route} from './gateway.mjs';
export {default} from '../build/worker/shim.mjs';
export class Members extends WorkerEntrypoint {
  fetch(request) {return route(request,this.env)}
}
JS
python3 - <<'PY'
from pathlib import Path
p=Path('client/wrangler.toml')
s=p.read_text().replace('main = "build/worker/shim.mjs"','main = "members/entry.mjs"').replace('[vars]\n','[vars]\nMEMBER_ORIGIN = "http://localhost:3000"\n',1)
p.write_text(s)
PY
npm --prefix client run check:members -- --write
npm --prefix client run check:members
node --test client/members/gateway.test.mjs
```
