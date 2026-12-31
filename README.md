# Chrono Silt

<p align="center">
  <img src="public/social-preview.png" alt="Chrono Silt: the title over a screenshot of the simulation">
</p>
<p align="center">
  <strong><a href="https://nauja.github.io/chronosilt/">▶ Try the demo</a> · <a href="https://nauja.github.io/chronosilt/research-paper.pdf">📄 Read the paper</a></strong>
</p>

**Chrono Silt** is an interactive simulation of *Ephemeral Memory Sand*: hundreds of agents that move together without ever seeing each other. Each one leaves its direction of travel in the sand and follows the directions it finds there. The sand has a life of its own, because every trace slowly rotates as it fades.

## How it works

The sand is a grid. Each cell stores a small arrow **m**: its angle is a remembered direction, and its length (0 to 1) is how strong that memory is. Every step applies four rules.

**1. Steer.** Each agent reads the sand just ahead of it and turns toward the stored direction. Stronger traces pull harder, and a little noise is added:

$$\psi \leftarrow \psi + \alpha\,|\mathbf{m}|\,\Delta\psi\,\Delta t + \text{noise}$$

Here $\psi$ is the agent's heading and $\Delta\psi$ is the angle between it and the trace. The turning rate is capped so that agents cannot spin inside a single cell.

**2. Move.** Each agent advances at constant speed along its heading $\mathbf{h}$. The edges wrap around:

$$\mathbf{x} \leftarrow \mathbf{x} + v_0\,\mathbf{h}\,\Delta t$$

**3. Deposit.** The agent blends its heading into the cell beneath it:

$$\mathbf{m} \leftarrow \mathbf{m} + \eta\,(\mathbf{h} - \mathbf{m})$$

**4. Fade and rotate.** Every cell loses a little strength and turns by a small angle:

$$\mathbf{m} \leftarrow \lambda\,R(\omega\,\Delta t)\,\mathbf{m}$$

All agents read the same sand before any of them writes to it, so their order does not matter. The full rules and analysis are in the [research paper](https://nauja.github.io/chronosilt/research-paper.pdf).

## What happens

These results come from the paper's experiments, with 350 agents and the default settings:

- **Order emerges.** From a random start, the agents form a single flow within about 20 seconds. Whirlpools are common at first, but they are temporary.
- **The flow turns more slowly than the sand.** It rotates at about 0.31 rad/s while the sand rotates at 0.55 rad/s, because agents keep overwriting old traces with their current heading. A simple theory predicts 0.33 rad/s.
- **The sand remembers.** If every agent's heading is randomized at once, the group recovers its previous direction in about a second.

## How it compares

| Model | What agents respond to | What happens to the trace |
|---|---|---|
| [Vicsek flocking](https://doi.org/10.1103/PhysRevLett.75.1226) | Headings of nearby agents | No trace |
| [Chiral Vicsek](https://doi.org/10.1103/PhysRevLett.119.058002) | Nearby agents, and each agent also spins | No trace |
| [Active walkers](https://doi.org/10.1103/PhysRevE.56.2527) | Amount of past traffic | Fades |
| [*Physarum* agents](https://doi.org/10.1162/artl.2010.16.2.16202) | Amount of trail deposited | Fades and spreads |
| [Directed pheromones](https://arxiv.org/abs/1108.3495) | Direction of deposited trails | Disappears, but its direction never changes |
| **Chrono Silt** | Direction and strength stored in the sand | **Fades and rotates** |

- **Compared with flocking models**, the agents line up just as well, but the order is kept in the environment. In our tests, simplified Vicsek-type agents whose headings were randomized lined up again in an unrelated direction.
- **Compared with most trail models**, the trace says which *way* to go, not only where others have been.
- **The closest earlier work** is the directed-pheromone model of Boissard, Degond and Motsch, which already stored directions in trails. What Chrono Silt adds is a shared field whose stored directions rotate over time.

The paper covers the theory, the measurements, the limitations and the full list of references.

## Controls

| Control | Effect |
|---|---|
| Preset | Starting layout: whirlpools, braided highway, twin vortices or radial burst |
| Stir / Spawn | Drag on the canvas to swirl the sand, or to add agents in place of the oldest ones |
| Trail Rotation (ω) | Speed and direction in which the sand turns |
| Steering Strength (α) | How strongly agents follow traces |
| Memory Decay (λ) | How long traces last; higher values last longer |
| Agent Count (N) | Number of agents |
| Global Volume | Volume of all sounds |
| Chime Volume | Volume of the chimes and their echoes |
| Ambient Volume | Volume of the ambient chord |
| Chime Radius | How far around a chime other agents stay silent; higher values play fewer chimes |
| Chime Angle | How sharply an agent has to run into a trail to play a chime; higher values play fewer chimes |

**Sound** is off by default; turn it on with the speaker button. The sand's strength and directions shape an ambient chord. It changes slowly, to be relaxing. A chime rings when agents run into a trail that crosses their path, louder for harder collisions, and stirring adds wind. The chord dips under each chime, then comes back.

## Run locally

You need [Node.js](https://nodejs.org/) (the deployment uses version 22) and [Rust](https://rustup.rs/).

```sh
npm install
npm run dev
```

The simulation and its sound are written in Rust and run in the browser as WebAssembly. After changing them, run `npm run wasm` and the page reloads. `cargo test` checks them.

| Directory | Content |
|---|---|
| [`crates/core`](crates/core) | The simulation and its sound |
| [`crates/web`](crates/web) | Their WebAssembly interface |
| [`crates/pi2b`](crates/pi2b) | The Raspberry Pi firmware |
| [`paper`](paper) | The research paper, and its [experiments](paper/code) |
| [`sound`](sound) | The script that makes the sound of the chimes |
| [`src`](src) | The website: interface and WebGL drawing |

## Run on a Raspberry Pi

[`crates/pi2b`](crates/pi2b) is a firmware that runs the simulation without an operating system, on a Raspberry Pi 2B with a 5-inch touchscreen.

## License

**Chrono Silt** is available under the [MIT License](LICENSE).
