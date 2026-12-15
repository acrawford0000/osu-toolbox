// An original, local electric-piano loop for the fictional library. No remote
// songs or recorded audio. Render once on demand, straight into a mono WAV.
export function sampleAudio(id: string): ArrayBuffer {
  const rate = 24000;
  const seed = Array.from(id).reduce((a, c) => a + c.charCodeAt(0), 0);
  const beat = 60 / (88 + (seed % 22));
  const bars = 12;
  const samples = new Float32Array(Math.ceil(rate * beat * bars * 4));
  function note(start: number, pitch: number, duration: number, gain: number) {
    const omega = (Math.PI * 2 * 440 * 2 ** ((pitch - 69 + (seed % 5)) / 12)) / rate;
    const offset = Math.floor(start * rate * beat);
    const length = Math.min(samples.length - offset, Math.floor(duration * rate * beat));
    for (let i = 0; i < length; i++) {
      const phase = i * omega;
      const envelope = Math.min(1, i / 170, (length - i) / 1900) * Math.exp((-3.5 * i) / length);
      const tone = Math.sin(phase + 0.34 * Math.sin(2 * phase)) + 0.13 * Math.sin(3 * phase);
      samples[offset + i] = samples[offset + i]! + gain * envelope * tone;
    }
  }
  const chords = [
    [41, 57, 60, 64, 67],
    [43, 55, 59, 62, 65],
    [40, 55, 59, 64, 67],
    [45, 57, 60, 64, 71],
  ];
  for (let bar = 0; bar < bars; bar++) {
    const chord = chords[bar % 4]!;
    note(bar * 4, chord[0]!, 2.9, 0.2);
    note(bar * 4 + 2.5, chord[0]! + 12, 1.45, 0.12);
    for (let k = 1; k < 5; k++) {
      note(bar * 4 + 0.02 * k, chord[k]!, 3.9, 0.095);
      note(bar * 4 + 1.75 + 0.036 * k, chord[k]!, 2, 0.045);
    }
    for (const [index, step] of [0, 0.75, 1.5, 2.5, 3].entries()) {
      const key = 1 + ((seed + bar + index * 3) % 4);
      note(bar * 4 + step, chord[key]! + 12, 1.5, index === 0 ? 0.115 : 0.075);
    }
  }
  const pcm = new ArrayBuffer(44 + samples.length * 2);
  const out = new DataView(pcm);
  const tag = (offset: number, text: string) =>
    new Uint8Array(pcm).set(new TextEncoder().encode(text), offset);
  tag(0, 'RIFF');
  out.setUint32(4, pcm.byteLength - 8, true);
  tag(8, 'WAVEfmt ');
  out.setUint32(16, 16, true);
  out.setUint16(20, 1, true);
  out.setUint16(22, 1, true);
  out.setUint32(24, rate, true);
  out.setUint32(28, rate * 2, true);
  out.setUint16(32, 2, true);
  out.setUint16(34, 16, true);
  tag(36, 'data');
  out.setUint32(40, pcm.byteLength - 44, true);
  samples.forEach((v, i) => out.setInt16(44 + i * 2, Math.max(-1, Math.min(1, v)) * 32767, true));
  return pcm;
}
