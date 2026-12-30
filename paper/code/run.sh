#!/bin/sh
# Runs all experiments of the paper in the current directory, then regenerates data and figures.
set -e
here=$(cd "$(dirname "$0")" && pwd); export LC_ALL=C; J=${JOBS:-$(nproc)}
cargo build --release --manifest-path "$here/Cargo.toml" --target-dir "$here/../../target"
cp "$here/../../target/release/chronosilt-paper" sim
{ for s in 1 2 3 4 5 6 7 8; do
  for w in 0 .1 .2 .35 .55 .8 1 1.25 1.5; do echo "tag=omega w=$w seed=$s"; done
  for l in .95 .96 .97 .98 .988 .992 .995 .998; do echo "tag=lam lam=$l seed=$s"; done
  for a in .5 1 2 3 4.5 6 8 10; do echo "tag=alpha a=$a seed=$s"; done
  for m in 1 2; do echo "tag=base model=$m seed=$s"; done; done
  for s in 1 2 3 4 5 6; do for w in 0 .55 1.5; do for g in .15 .5 .8 1 1.2 1.4 1.6 1.8 2 2.2 2.4 2.7 3; do echo "tag=sig w=$w sig=$g seed=$s"; done; done; done
} | xargs -P "$J" -L1 ./sim > sweep.txt
{ for s in 1 2 3 4 5 6 7 8; do for w in .7 .9 1.1 1.2 1.3 1.4; do echo "tag=fine w=$w seed=$s"; done; done
  for s in 1 2 3 4; do for w in .55 1.5; do echo "tag=size L=2 w=$w seed=$s"; done; done
  for s in 1 2 3; do echo "tag=size L=3 w=.55 seed=$s T=160"; done
} | xargs -P "$J" -L1 ./sim > fine.txt
for s in 1 2 3 4 5 6 7 8; do echo "tag=jones model=3 T=60 seed=$s"; done | xargs -P "$J" -L1 ./sim > jones.txt
mkdir -p series
{ for s in $(seq 1 16); do for w in 0 .55; do echo "tag=ts$w w=$w ts=25 T=80 seed=$s"; done; done
  # Pairs of runs: headings are only randomized in the second one.
  for s in $(seq 1 64); do for c in "0" "1 scr=100"; do
    for m in 0 1 2; do echo "tag=scr${m}_$c model=$m ts=62 T=112 seed=$s"; done
    echo "tag=scr9_$c w=0 ts=62 T=112 seed=$s"; done; done
} | xargs -P "$J" -L1 sh -c './sim "$@" > "series/$(echo "$*" | tr " =" "__")"' _
cat series/* > series.txt
./sim tag=silt snap=1 T=100 > /dev/null; ./sim tag=lock w=1.5 snap=1 T=200 > /dev/null
./sim tag=vic model=1 snap=1 T=100 > /dev/null
./sim tag=phys model=3 snap=1 T=60 > /dev/null
./sim summary > summary.txt; ./sim figures "$here/.."
