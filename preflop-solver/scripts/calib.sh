#!/bin/bash
# usage: calib.sh <preset> <minutes> <ref-kind> <ref-prefix> "A_POS A_PLAY A_INIT K_SPR A_MULTI" ...
cd "$(dirname "$0")/.."
preset=$1; min=$2; kind=$3; prefix=$4; shift 4
for combo in "$@"; do
  set -- $combo
  echo "=== A_POS=$1 A_PLAY=$2 A_INIT=$3 K_SPR=$4 A_MULTI=$5"
  A_POS=$1 A_PLAY=$2 A_INIT=$3 K_SPR=$4 A_MULTI=$5 LIMP=${LIMP:-0} ./target/release/preflop-solver solve $preset $min out/calib.bin | grep -E 'epoch 60/'
  node scripts/compare.mjs out/calib.bin $kind $prefix | cut -c1-150
done
