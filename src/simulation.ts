// The simulation is written in Rust, in crates/core. This is the TypeScript side of crates/web/src/lib.rs.
import wasmUrl from '../target/wasm32-unknown-unknown/web/chronosilt_web.wasm?url';
import type { SandMetrics } from './sandAudio';

// Rust identifies presets and tools by their position in these lists.
export const PRESETS = ['Spontaneous Whirlpools', 'Braided Highway', 'Twin Vortices', 'Radial Burst'] as const;
export const TOOLS = ['Stir Vortex', 'Spawn Agents'] as const;
export type Preset = typeof PRESETS[number];
export type Tool = typeof TOOLS[number];
/** `chimeAngle` is in degrees. */
export type Settings = { omega: number; alpha: number; decay: number; tool: Tool; brushSize: number; chimeRadius: number; chimeAngle: number };
/** The start of a collision, at a position from 0 to 1 across the canvas. */
export type Hit = { agent: number; x: number; y: number; strength: number };

type Exports = {
  memory: WebAssembly.Memory;
  init(width: number, height: number, seedHigh: number, seedLow: number): void;
  resize(width: number, height: number): void;
  cols(): number;
  rows(): number;
  reset(preset: number, count: number): void;
  clear_sand(): void;
  set_agent_count(count: number): void;
  configure(omega: number, alpha: number, decay: number, tool: number, brush: number, chimeRadius: number, chimeAngle: number): void;
  advance(elapsed: number): number;
  pause(): void;
  step(): number;
  hits(): number;
  glow(agent: number): void;
  pointer_down(x: number, y: number): void;
  pointer_move(x: number, y: number): number;
  pointer_up(): void;
  field(): number;
  measure(): number;
  build_vertices(): void;
  line_count(): number;
  lines(): number;
  spark_count(): number;
  sparks(): number;
};

// A new module cannot take over from one that is running: start again.
if (import.meta.hot) import.meta.hot.accept(() => location.reload());

/** Arrays returned by this class are views of the module's memory: use them before calling anything else. */
export class Simulation {
  private constructor(private wasm: Exports) {}

  /** The same seed, below 2^32, always gives the same simulation. It is random by default. */
  static async load(seed?: number): Promise<Simulation> {
    const response = await fetch(wasmUrl);
    if (!response.ok) throw new Error(`Unable to load the simulation (HTTP ${response.status})`);
    const { instance } = await WebAssembly.instantiate(await response.arrayBuffer());
    const wasm = instance.exports as unknown as Exports;
    const [high, low] = seed === undefined ? crypto.getRandomValues(new Uint32Array(2)) : [0, seed];
    wasm.init(700, 700, high, low);
    return new Simulation(wasm);
  }

  get cols() { return this.wasm.cols(); }
  get rows() { return this.wasm.rows(); }

  /** Fits the world to a canvas of this size in CSS pixels, keeping its content centered. */
  resize(width: number, height: number) { this.wasm.resize(width, height); }
  reset(preset: Preset, count: number) { this.wasm.reset(PRESETS.indexOf(preset), count); }
  clearSand() { this.wasm.clear_sand(); }
  setAgentCount(count: number) { this.wasm.set_agent_count(count); }
  configure({ omega, alpha, decay, tool, brushSize, chimeRadius, chimeAngle }: Settings) { this.wasm.configure(omega, alpha, decay, TOOLS.indexOf(tool), brushSize, chimeRadius, chimeAngle * Math.PI / 180); }

  /** Adds the seconds elapsed since the last frame, and returns how many times to call `step`. */
  advance(elapsed: number) { return this.wasm.advance(elapsed); }
  /** Forgets the time that was not simulated yet. */
  pause() { this.wasm.pause(); }
  /** Runs one step and returns the collisions that started during it. */
  step(): Hit[] {
    const count = this.wasm.step();
    if (!count) return [];
    const data = new Float64Array(this.wasm.memory.buffer, this.wasm.hits(), count * 4);
    return Array.from({ length: count }, (_, i) => ({ agent: data[i * 4], x: data[i * 4 + 1], y: data[i * 4 + 2], strength: data[i * 4 + 3] }));
  }
  /** Makes an agent glow, for a collision that plays a chime. */
  glow(agent: number) { this.wasm.glow(agent); }

  // Pointer positions go from 0 to 1 across the canvas.
  pointerDown(x: number, y: number) { this.wasm.pointer_down(x, y); }
  /** Returns the distance covered, as a part of the size of the canvas. */
  pointerMove(x: number, y: number) { return this.wasm.pointer_move(x, y); }
  pointerUp() { this.wasm.pointer_up(); }

  /** The sand: x and y of each cell, row by row. */
  field() { return new Float32Array(this.wasm.memory.buffer, this.wasm.field(), this.cols * this.rows * 2); }

  /** Vertices in clip space: `lines` has the wakes, two points (x, y) each; `sparks` has x, y and glow for each agent. */
  vertices() {
    this.wasm.build_vertices();
    const { buffer } = this.wasm.memory;
    return {
      lines: new Float32Array(buffer, this.wasm.lines(), this.wasm.line_count() * 4),
      sparks: new Float32Array(buffer, this.wasm.sparks(), this.wasm.spark_count() * 3),
    };
  }

  measure(): SandMetrics {
    const [energy, north, east, south, west, curl, curlBias, area] = new Float64Array(this.wasm.memory.buffer, this.wasm.measure(), 8);
    return { energy, quadrants: [north, east, south, west], curl, curlBias, area };
  }
}
