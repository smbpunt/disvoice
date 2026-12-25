#!/bin/bash
# usage: t188-run.sh suffix plan...
B=/Users/bastien/orca/projects/ts-discord/.claude/worktrees/agent-a9c78df8dc07aafd9/target/release/disvoice
s=$1; shift
for p in "$@"; do
  for n in $(seq 1 360); do
    i=$(ioreg -c IOHIDSystem | awk '/HIDIdleTime/{print int($NF/1000000000); exit}')
    l=$(sysctl -n vm.loadavg | awk '{print int($2)}')
    [ "$i" -gt 600 ] && [ "$l" -lt 3 ] && break; sleep 20
  done
  [ "$i" -gt 600 ] || { echo "gave up before $p"; exit 1; }
  $B --proto-backdrop $p --measure-out /tmp/t188-$p$s.txt; echo "$p exit $?"
done
