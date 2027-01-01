#!/bin/bash
# Integration tests: the real Framyne binary against real TigerVNC servers in Docker.
# Usage: tests/integration/run.sh [path-to-framyne]
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
BIN="${1:-$ROOT/framyne}"
case "$BIN" in /*) ;; *) BIN="$(pwd)/$BIN" ;; esac
if [ ! -x "$BIN" ]; then
  echo "Framyne binary not found or not executable: $BIN" >&2
  exit 2
fi

IMAGE=framyne-vnc-test
NONE_NAME=framyne-vnc-none
PASS_NAME=framyne-vnc-pass
PASSWORD=framyne1

cleanup() {
  docker rm -f "$NONE_NAME" "$PASS_NAME" >/dev/null 2>&1 || true
}
trap cleanup EXIT

echo "== building TigerVNC test image"
docker build -q -t "$IMAGE" "$ROOT/tests/integration/vnc" >/dev/null || { echo "docker build failed" >&2; exit 1; }
cleanup
docker run -d --rm --name "$NONE_NAME" -p 127.0.0.1::5900 -e VNC_MODE=none "$IMAGE" >/dev/null
docker run -d --rm --name "$PASS_NAME" -p 127.0.0.1::5900 -e VNC_MODE=vnc -e VNC_PASSWORD="$PASSWORD" "$IMAGE" >/dev/null

wait_ready() {
  name="$1"
  for _ in $(seq 1 60); do
    if docker logs "$name" 2>&1 | grep -q "Listening for VNC connections"; then return 0; fi
    sleep 0.5
  done
  echo "server $name did not become ready" >&2
  docker logs "$name" 2>&1 | tail -20 >&2
  return 1
}
wait_ready "$NONE_NAME" || exit 1
wait_ready "$PASS_NAME" || exit 1
NONE_PORT="$(docker port "$NONE_NAME" 5900/tcp | head -1 | sed 's/.*://')"
PASS_PORT="$(docker port "$PASS_NAME" 5900/tcp | head -1 | sed 's/.*://')"
echo "passwordless server on 127.0.0.1:$NONE_PORT, password server on 127.0.0.1:$PASS_PORT"
sleep 1

FAILED=0
run_case() {
  name="$1"; want_code="$2"; shift 2
  expect1="$1"; shift
  expect2="${1:-}"
  if [ -n "$expect2" ]; then shift; fi
  out="$("$BIN" "$@" 2>&1)"
  code=$?
  ok=1
  if [ "$code" != "$want_code" ]; then ok=0; fi
  if ! printf '%s\n' "$out" | grep -qF -- "$expect1"; then ok=0; fi
  if [ -n "$expect2" ] && ! printf '%s\n' "$out" | grep -qF -- "$expect2"; then ok=0; fi
  if [ "$ok" = 1 ]; then
    echo "PASS  $name"
  else
    FAILED=1
    echo "FAIL  $name (exit $code, wanted $want_code)"
    printf '%s\n' "$out" | sed 's/^/      /'
  fi
}

run_case "passwordless connection receives the framebuffer" 0 \
  "connected url=vnc://127.0.0.1:$NONE_PORT" "pixels=ok" \
  "--selftest-connect=vnc://127.0.0.1:$NONE_PORT"

run_case "password connection authenticates and remembers in the vault" 0 \
  "connected url=vnc://127.0.0.1:$PASS_PORT" "vault-ok" \
  "--selftest-connect=vnc://127.0.0.1:$PASS_PORT" "--password=$PASSWORD"

run_case "password server without a password asks for one" 1 \
  "password-required url=vnc://127.0.0.1:$PASS_PORT" "" \
  "--selftest-connect=vnc://127.0.0.1:$PASS_PORT"

run_case "wrong password reports an authentication failure" 1 \
  "password-required url=vnc://127.0.0.1:$PASS_PORT" "Authentication failed" \
  "--selftest-connect=vnc://127.0.0.1:$PASS_PORT" "--password=totally-wrong"

run_case "two sessions connected at once (passwordless and password)" 0 \
  "pixels=ok" "vault-ok" \
  "--selftest-connect=vnc://127.0.0.1:$NONE_PORT" "--password=" \
  "--selftest-connect=vnc://127.0.0.1:$PASS_PORT" "--password=$PASSWORD"

multi_out="$("$BIN" --selftest-connect=vnc://127.0.0.1:$NONE_PORT --password= --selftest-connect=vnc://127.0.0.1:$PASS_PORT --password=$PASSWORD 2>&1)"
count="$(printf '%s\n' "$multi_out" | grep -c '^connected ')"
if [ "$count" = 2 ]; then echo "PASS  multi-session output has two connected sessions"; else FAILED=1; echo "FAIL  multi-session output had $count connected lines"; printf '%s\n' "$multi_out" | sed 's/^/      /'; fi

run_case "connection refused is explained clearly" 1 \
  "failed url=vnc://127.0.0.1:1" "refused the connection" \
  "--selftest-connect=vnc://127.0.0.1:1"

run_case "unresolvable host is explained clearly" 1 \
  "failed url=vnc://no-such-host.invalid:5900" "Could not find" \
  "--selftest-connect=vnc://no-such-host.invalid:5900"

run_case "invalid VNC URL is rejected before connecting" 2 \
  "invalid url=vnc://bad host:59x0" "The host name contains characters that are not allowed" \
  "--selftest-connect=vnc://bad host:59x0"

# Re-run the password case: the in-memory vault starts empty for each process, so the check above
# is repeated here only to confirm results are deterministic across runs.
run_case "password connection is repeatable" 0 \
  "connected url=vnc://127.0.0.1:$PASS_PORT" "vault-ok" \
  "--selftest-connect=vnc://127.0.0.1:$PASS_PORT" "--password=$PASSWORD"

if [ "$FAILED" = 0 ]; then
  echo "All integration checks passed."
  exit 0
fi
echo "Some integration checks failed." >&2
exit 1
