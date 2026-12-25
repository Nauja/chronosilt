# Reproducing the paper's experiments

`sim.c` is a C port of the simulation step in `src/main.tsx`, plus the baseline models.

    gcc -O3 -march=native -ffp-contract=off -o sim sim.c -lm
    ./sim w=0.55 seed=1          # model=0 this work, 1 Vicsek-type, 2 chiral Vicsek-type, 3 Physarum-type

Physarum-type baseline: `./sim model=3 G=200 N=6000 v=0.3125 sig=0 T=60 seed=1`.
Main options: `w` (omega), `a` (alpha), `lam` (lambda), `sig` (sigma), `L` (domain size), `T` (duration),
`scr=1` (scramble headings at `TS`), `ts=n` (print a time series every n steps), `snap=1` (save snapshots).
`run.sh` runs every experiment; `an.py` summarises the sweeps and evaluates the theory; `figs.py <paper dir>` writes `data/` and `figures/`.
