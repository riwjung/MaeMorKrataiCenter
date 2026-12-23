#!/bin/bash
# Run in frontend-client. Keep the fixture build separate from Wrangler assets.
set -eu
scratch=$(mktemp -d)
api_pid=''
web_pid=''
cleanup() {
  if [ -n "$api_pid" ]; then kill "$api_pid" 2>/dev/null || true; fi
  if [ -n "$web_pid" ]; then kill "$web_pid" 2>/dev/null || true; fi
  rm -rf "$scratch"
}
trap cleanup EXIT
trap 'exit 1' TERM INT
mkdir "$scratch/client"
cp -R public src package.json tsconfig.json next.config.ts "$scratch/client/"
ln -s "$PWD/node_modules" "$scratch/client/node_modules"
NEXT_PUBLIC_READING_API=http://127.0.0.1:3157 npm --prefix "$scratch/client" run build
node ../backend/client/summary/server.mjs &
api_pid=$!
python3 -m http.server 3156 --bind 127.0.0.1 --directory "$scratch/client/out" &
web_pid=$!
sleep 1
kill -0 "$api_pid" "$web_pid"
echo 'http://127.0.0.1:3156/reading/'
if [ "${1:-}" = "--test" ]; then
  node scripts/test-summary.mjs
else
  wait "$api_pid"
fi
