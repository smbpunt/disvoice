#!/bin/zsh
# Lance toutes les combinaisons de la T43 et garde la sortie.
BIN=/Users/bastien/orca/projects/ts-discord/.claude/worktrees/agent-a06943dce39ef7afb/target/release/examples/backdrop
OUT=/private/tmp/claude-501/s/471622431620/scratchpad/t43
for size in 1440x900 2560x1440; do
  for track in a b c d; do
    for theme in light dark; do
      shot=""
      if [ "$size" = "1440x900" ]; then shot="--shot $OUT/shot-$track-$theme.png"; fi
      echo "=== $track $theme $size"
      $BIN --track $track --theme $theme --size $size --measure ${=shot} 2>/dev/null
    done
  done
done
