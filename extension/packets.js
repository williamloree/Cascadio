// Groups the sound in packets of 10 ms, left and right in turn.
class Packets extends AudioWorkletProcessor {
  packet = new Float32Array(960);
  at = 0;

  process([input]) {
    // Nothing connected for an instant: silence, so that the pace is kept.
    const [left, right = left] = input;
    for (let i = 0; i < 128; i++) {
      this.packet[this.at++] = left ? left[i] : 0;
      this.packet[this.at++] = right ? right[i] : 0;
      if (this.at === this.packet.length) {
        this.port.postMessage(this.packet.buffer, [this.packet.buffer]);
        this.packet = new Float32Array(960);
        this.at = 0;
      }
    }
    return true;
  }
}
registerProcessor("packets", Packets);
