// Plays the sound of crates/core/src/sound.rs, on the audio thread of the browser. This is the JavaScript side of
// crates/web/src/sound.rs, and `sandAudio.ts` sends the messages.
//
// This file is served as it is: it cannot import anything, and has to be JavaScript.

class SoundProcessor extends AudioWorkletProcessor {
  constructor({ processorOptions: { module, files } }) {
    super();
    this.wasm = new WebAssembly.Instance(new WebAssembly.Module(module)).exports;
    files.forEach((file, i) => {
      const address = this.wasm.sound_file(i, file.byteLength);
      new Uint8Array(this.wasm.memory.buffer, address, file.byteLength).set(new Uint8Array(file));
    });
    if (!this.wasm.sound_init()) throw new Error('Unknown sound format');
    this.port.onmessage = ({ data: [type, ...values] }) => {
      if (type === 'update') this.wasm.sound_update(...values);
      else if (type === 'brush') this.wasm.sound_brush(...values);
      else if (type === 'volumes') this.wasm.sound_volumes(...values);
      else if (type === 'chime') {
        const [agent, x, y, strength] = values;
        if (this.wasm.sound_chime(x, y, strength)) this.port.postMessage(agent);
      }
    };
    this.port.postMessage('ready');
  }

  process(_inputs, [[left, right]]) {
    const address = this.wasm.sound_render(left.length);
    const frames = new Float32Array(this.wasm.memory.buffer, address, left.length * 2);
    for (let i = 0; i < left.length; i++) {
      left[i] = frames[i * 2];
      right[i] = frames[i * 2 + 1];
    }
    return true;
  }
}

registerProcessor('chronosilt-sound', SoundProcessor);
