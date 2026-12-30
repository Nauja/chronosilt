# Reproducing the paper's experiments

This crate runs the simulation of [`crates/core`](../../crates/core), the same code as the website, and measures it. It also has the baseline models that the paper compares it with.

    cargo run --release -p chronosilt-paper -- w=0.55 seed=1

| Option | Meaning |
|---|---|
| `model` | 0 this work, 1 Vicsek type, 2 chiral Vicsek type, 3 *Physarum* type |
| `w`, `a`, `lam`, `sig` | omega, alpha, lambda and sigma |
| `L`, `T`, `seed` | Side of the domain, duration in seconds and random seed |
| `scr=t` | Randomize all headings after `t` seconds |
| `ts=n` | Print a time series, every `n` steps |
| `snap=1` | Save snapshots |
| `tag` | Name of the run in the results |

`run.sh` runs every experiment in the current directory, then updates `data/` and `figures/`: run it from an empty one. It ends with two commands that read the results in the current directory:

- `chronosilt-paper summary` summarises the sweeps, next to the predictions of the theory;
- `chronosilt-paper figures <paper directory>` writes the data and figures.
