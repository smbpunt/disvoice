#!/bin/zsh
# T75 measures: every case in a fresh process, 3 runs each.
# Usage: run_all.sh <output dir>. Images: `--case gen` first.
set -u
ROOT=${0:A:h}/../../../..
BIN=$ROOT/target/release/examples/proto_images
OUT=${1:?output dir}
mkdir -p $OUT
load() { echo "charge $(uptime | sed 's/.*averages: //') rustc=$(pgrep -x rustc | wc -l | tr -d ' ')"; }
run() { # name alloc args...
  local name=$1 alloc=$2; shift 2
  echo "=== $name"
  { load; T75_ALLOC=$alloc $BIN "$@"; load; } > $OUT/$name.txt 2>&1
}
$BIN --case decode > $OUT/decode.txt 2>&1
if [ "${BATCH:-1}" = 2 ]; then
  for i in 1 2 3; do
    run a-temoin-sys-$i sys --case a --cache own --no-images
    run a-own-sys-$i sys --case a --cache own
    run a-own320-sys-$i sys --case a --cache own --side 320
    run a-own240-sys-$i sys --case a --cache own --side 240
    run a-own-mmap-$i mmap --case a --cache own
    run c-frozen-sys-$i sys --case c --cache own --gif frozen
    run c-hover-sys-$i sys --case c --cache own --gif hover
    run c-hoverstream-sys-$i sys --case c --cache own --gif hover-stream
    run c-stream-sys-$i sys --case c --cache own --gif stream
    run c-hoverstream-mmap-$i mmap --case c --cache own --gif hover-stream
  done
  echo done
  exit 0
fi
for i in 1 2 3; do
  run a-temoin-sys-$i sys --case a --cache own --no-images
  run a-gpui-sys-$i sys --case a --cache gpui
  run a-own-sys-$i sys --case a --cache own
  run a-temoin-mmap-$i mmap --case a --cache own --no-images
  run a-gpui-mmap-$i mmap --case a --cache gpui
  run a-own-mmap-$i mmap --case a --cache own $([ $i = 1 ] && echo "--shot $OUT/a-own-mmap-1.png")
  run b-gpui-sys-$i sys --case b --cache gpui
  run b-gpui-mmap-$i mmap --case b --cache gpui
  run c-gpui-anim-mmap-$i mmap --case c --cache gpui --gif animated
  run c-own-anim-mmap-$i mmap --case c --cache own --gif animated
  run c-own-frozen-mmap-$i mmap --case c --cache own --gif frozen
  run c-own-hover-mmap-$i mmap --case c --cache own --gif hover
  run c-own-stream-mmap-$i mmap --case c --cache own --gif stream
done
run a-gpui-element-sys-1 sys --case a --cache gpui --attach element
run a-none-sys-1 sys --case a --cache none
echo done
