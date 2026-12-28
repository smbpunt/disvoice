#!/usr/bin/env bash
# Checks a Docker image already built here (F553):
#   scripts/check-image.sh server <image>
#   scripts/check-image.sh music <image>
#
# Server: neither `yt-dlp` nor the music program inside. Music: no `yt-dlp`
# inside, and the program works closed in like in docker-compose.yml. It is
# given a fake `yt-dlp` and no network: nothing is contacted nor downloaded.
set -euo pipefail

kind=${1:-}
image=${2:-}
container=""

fail() {
  echo "$image: $1" >&2
  exit 1
}

clean() {
  if [[ -n "$container" ]]; then docker rm -fv "$container" >/dev/null; fi
}
trap clean EXIT

# The image holds a file named $1, and none whose path matches $2. The first
# proves that the list is the right one.
check_files() {
  local files
  container=$(docker create "$image")
  files=$(docker export "$container" | tar -t)
  clean
  container=""
  grep -Eq "(^|/)$1\$" <<<"$files" || fail "no $1 inside"
  if grep -Ei "$2" <<<"$files"; then fail "these files must not be inside"; fi
}

# The fake `yt-dlp`. It leaves a process behind, which has to be killed and
# waited for: nothing else in the container does it. It also starts as many
# others as it can.
# shellcheck disable=SC2016 # expanded in the container
fake='#!/bin/sh
/bin/sleep 600 &
echo $! >/data/orphan
(
  n=0
  while [ $n -lt 400 ]; do
    /bin/sleep 600 &
    n=$((n + 1))
    echo $n >/data/started
  done
) 2>/dev/null
echo 2026.01.01
'

# The program is process 1. No `--pids-limit`: some kernels ignore it, and the
# limit of the program has to be enough.
check_program() {
  # shellcheck disable=SC2016 # expanded in the container
  container=$(docker run -d --network none --read-only --tmpfs /tmp:size=16m \
    --cap-drop ALL --security-opt no-new-privileges:true --memory 768m \
    -e DISVOICE_MUSIC_SERVER=127.0.0.1:7443 -e DISVOICE_MUSIC_YT_DLP=/data/fake \
    -e FAKE="$fake" --entrypoint /bin/sh "$image" -c '
      printf "%s" "$FAKE" >/data/fake
      chmod 700 /data/fake
      exec disvoice-music')
  local log=""
  for _ in {1..30}; do
    log=$(docker logs "$container" 2>&1)
    if [[ "$log" == *"yt-dlp 2026.01.01"* ]]; then break; fi
    sleep 1
  done
  echo "$log"
  [[ "$log" =~ companion_key\ =\ \"[0-9a-f]{64}\" ]] || fail "its key is not shown"
  [[ "$log" == *"yt-dlp 2026.01.01"* ]] || fail "yt-dlp not started"
  # shellcheck disable=SC2016 # expanded in the container
  docker exec "$container" sh -c 'test -s /data/orphan && test ! -e "/proc/$(cat /data/orphan)"' \
    || fail "the orphan of yt-dlp is still there"
  local started
  started=$(docker exec "$container" cat /data/started)
  echo "processes started before the limit: $started"
  ((started > 20 && started < 256)) || fail "the number of processes is not limited"
  # Neither root, nor the account of the other images: the limit counts by
  # account.
  [[ $(docker exec "$container" id -u) == 10002 ]] || fail "does not have its own account"
  docker stop -t 10 "$container" >/dev/null
  [[ $(docker inspect -f '{{.State.ExitCode}}' "$container") == 0 ]] || fail "does not stop cleanly"
}

# A volume of another account, one made by an older image for example.
check_foreign_volume() {
  clean
  container=$(docker run -d --network none --user 10001:10001 \
    -e DISVOICE_MUSIC_SERVER=127.0.0.1:7443 "$image")
  for _ in {1..30}; do
    if [[ $(docker inspect -f '{{.State.Running}}' "$container") == false ]]; then break; fi
    sleep 1
  done
  local log
  log=$(docker logs "$container" 2>&1)
  echo "$log"
  [[ "$log" == *"belongs to account 10002"*"runs as account 10001"* ]] \
    || fail "does not say whose the folder is"
  [[ $(docker inspect -f '{{.State.ExitCode}}' "$container") != 0 ]] || fail "works without its folder"
}

[[ -n "$image" ]] || fail "usage: check-image.sh server|music <image>"
case "$kind" in
  server) check_files disvoice-server 'yt[-_]dlp|disvoice-music' ;;
  music)
    check_files disvoice-music 'yt[-_]dlp|disvoice-server'
    check_program
    check_foreign_volume
    ;;
  *) fail "usage: check-image.sh server|music <image>" ;;
esac
echo "$image: good"
