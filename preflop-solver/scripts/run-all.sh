#!/bin/bash
# 7개 설정을 순서대로 푼다. usage: run-all.sh  (로그: out/run.log)
cd "$(dirname "$0")/.."
mkdir -p out
for job in "mtt40 50" "mtt20 30" "mtt60 50" "mtt10 15" "mtt100 60" "cash100 60" "cash300 100"; do
  set -- $job
  echo "=== $1 start $(date '+%m-%d %H:%M')" >> out/run.log
  ./target/release/preflop-solver solve $1 $2 out/$1.bin >> out/run.log 2>&1
  echo "=== $1 done $(date '+%m-%d %H:%M') exit $?" >> out/run.log
done
echo "ALL DONE $(date '+%m-%d %H:%M')" >> out/run.log
