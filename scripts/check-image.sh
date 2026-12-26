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

# The program is process 1. Its fake `yt-dlp` leaves a process behind, which
# has to be killed and waited for: nothing else in the container does it.
check_program() {
  container=$(docker run -d --network none --read-only --tmpfs /tmp:size=16m \
    --cap-drop ALL --security-opt no-new-privileges:true --pids-limit 256 --memory 768m \
    -e DISVOICE_MUSIC_SERVER=127.0.0.1:7443 -e DISVOICE_MUSIC_YT_DLP=/data/fake \
    --entrypoint /bin/sh "$image" -c '
      printf "%s\n" "#!/bin/sh" "/bin/sleep 600 &" "echo \$! >/data/orphan" "echo 2026.01.01" >/data/fake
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
  [[ $(docker exec "$container" id -u) != 0 ]] || fail "runs as root"
  docker stop -t 10 "$container" >/dev/null
  [[ $(docker inspect -f '{{.State.ExitCode}}' "$container") == 0 ]] || fail "does not stop cleanly"
}

[[ -n "$image" ]] || fail "usage: check-image.sh server|music <image>"
case "$kind" in
  server) check_files disvoice-server 'yt[-_]dlp|disvoice-music' ;;
  music)
    check_files disvoice-music 'yt[-_]dlp|disvoice-server'
    check_program
    ;;
  *) fail "usage: check-image.sh server|music <image>" ;;
esac
echo "$image: good"
