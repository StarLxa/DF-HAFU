#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
umask 077
[ ! -f "$HOME/.cargo/env" ] || source "$HOME/.cargo/env"
export HAFU_PORT="${HAFU_PORT:-3210}"
export HAFU_DIR="${HAFU_DIR:-$PWD/data}"
url="http://127.0.0.1:$HAFU_PORT"
if curl -fsS --max-time 2 "$url/" 2>/dev/null | grep -q 'HAFU'; then
    open "$url/"
    exit 0
fi
cargo build --locked
( for (( i=0;i<50;i++ )); do
    if curl -fsS --max-time 1 "$url/" 2>/dev/null | grep -q 'HAFU'; then open "$url/"; break; fi
    sleep .2
done ) &
exec ./target/debug/hafu-beta
