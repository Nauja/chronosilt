// The sound is written in Rust, in crates/core/src/sound.rs, and runs in soundWorklet.js. This is the page's side of it.
import wasmUrl from '../target/wasm32-unknown-unknown/web/chronosilt_web.wasm?url';
// Not inlined: some browsers refuse to load a worklet from a data URL.
import workletUrl from './soundWorklet.js?url&no-inline';
import type { Hit } from './simulation';

export type SandMetrics = {
  energy: number;
  quadrants: [number, number, number, number];
  curl: number;
  curlBias: number;
  /** Size of the world. */
  area: number;
};

/** The rate of the recordings, and the only one that the Rust code knows. Browsers convert it for the device. */
const SAMPLE_RATE = 48000;
/** In the order of `sound_file` in crates/web/src/sound.rs. */
const RECORDINGS = ['gyre-ambient.wav', 'gyre-chime.wav', 'gyre-wind.wav'];

async function download(url: string): Promise<ArrayBuffer> {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`Unable to load ${url} (HTTP ${response.status})`);
  return response.arrayBuffer();
}

export class SandAudio {
  private context: AudioContext | null = null;
  private node: AudioWorkletNode | null = null;
  private loading: Promise<void> | null = null;
  private volumes: [global: number, chimes: number, ambient: number] = [1, 1, 1];

  /** `onChime` gets the agent of each collision that plays a chime: not all do, when many are ringing. */
  constructor(private readonly baseUrl: string, private readonly onChime: (agent: number) => void) {}

  async start() {
    // Browsers only allow sound from a click, so this cannot wait for the downloads.
    const context = this.context ??= new AudioContext({ sampleRate: SAMPLE_RATE });
    const resumed = context.resume();
    this.loading ??= this.load(context).catch(error => { this.loading = null; throw error; });
    await Promise.all([resumed, this.loading]);
  }

  private async load(context: AudioContext) {
    if (!context.audioWorklet) throw new Error('Sound needs a browser with AudioWorklet, and a page on HTTPS or localhost.');
    const [module, files] = await Promise.all([
      download(wasmUrl),
      Promise.all(RECORDINGS.map(name => download(this.baseUrl + name))),
      context.audioWorklet.addModule(workletUrl),
    ]);
    const node = new AudioWorkletNode(context, 'chronosilt-sound', {
      numberOfInputs: 0,
      outputChannelCount: [2],
      processorOptions: { module, files },
    });
    await new Promise<void>((resolve, reject) => {
      node.onprocessorerror = () => reject(new Error('The sound failed to start.'));
      node.port.onmessage = () => resolve();
    });
    node.port.onmessage = ({ data: agent }) => this.onChime(agent);
    node.connect(context.destination);
    this.node = node;
    this.setVolumes(...this.volumes);
  }

  pause() {
    return this.context ? this.context.suspend() : Promise.resolve();
  }

  /** 1 is the normal volume, and 0 is silent. Can be called at any time, even before `start`. */
  setVolumes(global: number, chimes: number, ambient: number) {
    this.volumes = [global, chimes, ambient];
    this.node?.port.postMessage(['volumes', global, chimes, ambient]);
  }

  /** Messages wait while the sound is paused, and would all be heard at once when it continues: drop them instead. */
  private send(type: 'update' | 'brush' | 'chime', ...values: number[]) {
    if (this.context?.state === 'running') this.node?.port.postMessage([type, ...values]);
  }

  /** Makes the ambient chord follow the sand. */
  update({ energy, quadrants, curl, curlBias, area }: SandMetrics) { this.send('update', energy, ...quadrants, curl, curlBias, area); }
  /** Plays a chime for a collision, unless too many are ringing. */
  chime({ agent, x, y, strength }: Hit) { this.send('chime', agent, x, y, strength); }
  /** Makes wind for a brush at x, from 0 to 1, that covers this part of the canvas per second. */
  brush(speed: number, x: number) { this.send('brush', speed, x); }
}
