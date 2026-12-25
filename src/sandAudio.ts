export type SandMetrics = {
  energy: number;
  quadrants: [number, number, number, number];
  curl: number;
  curlBias: number;
};

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

export class SandAudio {
  private context: AudioContext | null = null;
  private source: AudioBufferSourceNode | null = null;
  private pluckBuffer: AudioBuffer | null = null;
  private activePlucks = 0;
  private windSource: AudioBufferSourceNode | null = null;
  private windFilter: BiquadFilterNode | null = null;
  private windGain: GainNode | null = null;
  private windPanner: StereoPannerNode | null = null;
  private chimeDelay: DelayNode | null = null;
  private gains: GainNode[] = [];
  private filter: BiquadFilterNode | null = null;
  private panner: StereoPannerNode | null = null;

  constructor(private readonly clipUrl: string) {}

  async start() {
    if (!this.context) {
      const AudioContextClass = window.AudioContext;
      if (!AudioContextClass) throw new Error('Web Audio is unavailable in this browser.');
      const context = new AudioContextClass();
      this.context = context;
      const resumeRequest = context.resume();
      const [droneResponse, chimeResponse, windResponse] = await Promise.all([
        fetch(this.clipUrl),
        fetch(this.clipUrl.replace('gyre-drone.wav', 'gyre-chime.wav')),
        fetch(this.clipUrl.replace('gyre-drone.wav', 'gyre-wind.wav')),
      ]);
      if (!droneResponse.ok || !chimeResponse.ok || !windResponse.ok) throw new Error('Could not load the generated audio samples.');
      const [buffer, pluckBuffer, windBuffer] = await Promise.all([
        context.decodeAudioData(await droneResponse.arrayBuffer()),
        context.decodeAudioData(await chimeResponse.arrayBuffer()),
        context.decodeAudioData(await windResponse.arrayBuffer()),
      ]);
      this.pluckBuffer = pluckBuffer;
      const source = context.createBufferSource();
      source.buffer = buffer;
      source.loop = true;
      this.source = source;

      const noteFrequencies = [130.81, 196.0, 293.66, 440.0];
      for (const frequency of noteFrequencies) {
        const band = context.createBiquadFilter();
        band.type = 'bandpass';
        band.frequency.value = frequency;
        band.Q.value = 3.2;
        const gain = context.createGain();
        gain.gain.value = 0;
        source.connect(band);
        band.connect(gain);
        this.gains.push(gain);
      }
      const sum = context.createGain();
      sum.gain.value = 0.45;
      for (const gain of this.gains) gain.connect(sum);
      this.filter = context.createBiquadFilter();
      this.filter.type = 'lowpass';
      this.filter.frequency.value = 300;
      this.filter.Q.value = 0.8;
      this.panner = context.createStereoPanner();
      sum.connect(this.filter);
      this.filter.connect(this.panner);
      this.panner.connect(context.destination);
      const delay = context.createDelay(1);
      delay.delayTime.value = 0.38;
      const feedback = context.createGain();
      feedback.gain.value = 0.26;
      const echoLevel = context.createGain();
      echoLevel.gain.value = 0.22;
      delay.connect(feedback); feedback.connect(delay);
      delay.connect(echoLevel); echoLevel.connect(context.destination);
      this.chimeDelay = delay;
      source.start();

      const windSource = context.createBufferSource();
      windSource.buffer = windBuffer;
      windSource.loop = true;
      this.windFilter = context.createBiquadFilter();
      this.windFilter.type = 'lowpass';
      this.windFilter.frequency.value = 220;
      this.windFilter.Q.value = 0.65;
      this.windGain = context.createGain();
      this.windGain.gain.value = 0;
      this.windPanner = context.createStereoPanner();
      windSource.connect(this.windFilter);
      this.windFilter.connect(this.windGain);
      this.windGain.connect(this.windPanner);
      this.windPanner.connect(context.destination);
      this.windSource = windSource;
      windSource.start();
      await resumeRequest;
      return;
    }
    await this.context.resume();
  }

  pause() {
    if (!this.context || this.context.state === 'closed') return Promise.resolve();
    return this.context.suspend();
  }

  update(metrics: SandMetrics) {
    const context = this.context;
    if (!context || context.state !== 'running' || !this.filter || !this.panner) return;
    const now = context.currentTime;
    const energy = Math.sqrt(Math.max(0, metrics.energy));
    for (let i = 0; i < this.gains.length; i++) {
      const amplitude = clamp(metrics.quadrants[i] * (0.08 + energy * 0.42), 0, 0.42);
      this.gains[i].gain.setTargetAtTime(amplitude, now, 0.18);
    }
    const curl = clamp(metrics.curl, 0, 1);
    this.filter.frequency.setTargetAtTime(300 + 1500 * curl, now, 0.24);
    this.filter.Q.setTargetAtTime(0.8 + 1.4 * curl, now, 0.24);
    const shimmer = Math.sin(now * 2.1) * 0.18 * curl;
    this.panner.pan.setTargetAtTime(clamp(metrics.curlBias * 0.12 * curl + shimmer, -0.3, 0.3), now, 0.3);
  }

  /** Plays a chime for an event at (x, y) in 0..1, louder with strength (0..1). Returns whether it was played. */
  pluckSpatial(x: number, y: number, strength: number): boolean {
    const context = this.context, buffer = this.pluckBuffer;
    if (!context || context.state !== 'running' || !buffer || this.activePlucks >= 28) return false;
    const chord = [0, 4, 7, 11, 14, 18, 19, 23];
    const zoneX = Math.min(3, Math.floor(clamp(x, 0, 0.999999) * 4));
    const zoneY = Math.min(1, Math.floor(clamp(y, 0, 0.999999) * 2));
    const semitones = chord[zoneY * 4 + zoneX];
    const rate = 2 ** (semitones / 12);
    const now = context.currentTime;
    const source = context.createBufferSource(), envelope = context.createGain(), pan = context.createStereoPanner();
    source.buffer = buffer; source.playbackRate.value = rate;
    envelope.gain.setValueAtTime(0.0001, now);
    envelope.gain.linearRampToValueAtTime(0.06 + 0.16 * Math.sqrt(clamp(strength, 0, 1)), now + 0.01);
    envelope.gain.exponentialRampToValueAtTime(0.0001, now + 1.4);
    pan.pan.value = clamp(x * 2 - 1, -1, 1);
    source.connect(envelope); envelope.connect(pan); pan.connect(context.destination);
    if (this.chimeDelay) pan.connect(this.chimeDelay);
    this.activePlucks++;
    source.onended = () => { this.activePlucks = Math.max(0, this.activePlucks - 1); source.disconnect(); envelope.disconnect(); pan.disconnect(); };
    source.start(now, 0.025); // The sample opens with 25 ms of silence, which would delay the chime.
    return true;
  }

  brush(speed: number, x: number) {
    const context = this.context;
    if (!context || context.state !== 'running' || !this.windSource || !this.windFilter || !this.windGain || !this.windPanner) return;
    const now = context.currentTime, intensity = clamp(speed / 1.1, 0, 1);
    this.windGain.gain.setTargetAtTime(intensity * 0.2, now, 0.055);
    this.windFilter.frequency.setTargetAtTime(220 + intensity * 2380, now, 0.075);
    this.windSource.playbackRate.setTargetAtTime(0.7 + intensity * 1.5, now, 0.075);
    this.windPanner.pan.setTargetAtTime(clamp(x * 2 - 1, -1, 1) * 0.65, now, 0.09);
  }
}
