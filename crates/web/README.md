# chronosilt-web

The WebAssembly module that runs the simulation and the sound of the [Chrono Silt website](https://nauja.github.io/chronosilt/). It is a thin layer over [`chronosilt-core`](../core): the interface and the WebGL drawing are in TypeScript.

## Build

From the root of the repository:

```sh
npm run wasm
```

This writes `target/wasm32-unknown-unknown/web/chronosilt_web.wasm`. `npm run dev` and `npm run build` do it too.

## Interface

The module needs no imports and no generated JavaScript. Its functions only take and return numbers; larger results stay in its memory, at the address that a function returns:

```js
const bytes = await (await fetch('chronosilt_web.wasm')).arrayBuffer();
const { exports: sim } = (await WebAssembly.instantiate(bytes)).instance;

sim.init(800, 480, 0, 42); // Canvas size, then the two halves of the seed
sim.reset(0, 350);         // Preset, number of agents

// For each frame:
for (let steps = sim.advance(1 / 60); steps > 0; steps--) sim.step();
const sand = new Float32Array(sim.memory.buffer, sim.field(), sim.cols() * sim.rows() * 2);
```

An address and the arrays made from it are only valid until the next call. There is a single simulation per instance of the module.

[`src/simulation.ts`](../../src/simulation.ts) wraps all of this in a typed class: when a function changes in `src/lib.rs`, change it there too.

The website plays the sound in a second instance, on the audio thread of the browser: the functions that start with `sound_`, in `src/sound.rs`, are for [`src/soundWorklet.js`](../../src/soundWorklet.js).

## License

[MIT](LICENSE)
