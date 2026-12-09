#!/bin/zsh
# Mesures de T56 (deuxième passe) : chaque essai dans un processus neuf,
# 3 passages. Usage : run_all.sh <dossier de sortie>. Aucune capture.
set -u
ROOT=${0:A:h}/../../../..
BIN=$ROOT/target/release/examples/chat_text
OUT=${1:?dossier de sortie}
mkdir -p $OUT
COMMON=(--thread list --jump top --italic geist-file --measure)
charge() { echo "charge $(uptime | sed 's/.*averages: //') rustc=$(pgrep -x rustc | wc -l | tr -d ' ')"; }
for theme in light dark; do
  for i in 1 2 3; do
    for only in a b; do
      echo "=== $only $theme $i"
      { charge; $BIN --theme $theme $COMMON --only $only; charge; } > $OUT/$only-$theme-$i.txt 2>&1
    done
  done
done
for case in largest search all reopen; do
  picker=category
  [ $case = search ] && picker=search
  for i in 1 2 3; do
    echo "=== c $case $i"
    { charge; $BIN --theme light $COMMON --only c --picker $picker --picker-case $case; charge; } > $OUT/c-$case-$i.txt 2>&1
  done
done
for i in 1 2 3; do
  echo "=== c all 14 px $i"
  { charge; EMOJI_SIZE=14 $BIN --theme light $COMMON --only c --picker category --picker-case all; charge; } > $OUT/c-all-14px-$i.txt 2>&1
done
echo fini
