// Keep the deadline in display time. Restarting the interval on each accepted
// callback would turn 144 → 60 into 48 and 144 → 75 into 72.
export class FramePacer {
  private deadline = 0;
  private hz = 0;
  private epoch?: number;

  due(at: number, hz: number, epoch?: number) {
    if (!Number.isFinite(hz) || hz < 10 || hz > 1000) {
      this.hz = 0;
      return true;
    }
    const period = 1000 / hz;
    if (hz !== this.hz || epoch !== this.epoch) {
      this.hz = hz;
      this.epoch = epoch;
      this.deadline = at + period;
      return true;
    }
    // Absorb timestamp rounding on a matching display. Discard missed slots
    // after a stall rather than queuing catch-up draws.
    const delta = at - this.deadline + Math.min(1, period * 0.12);
    if (delta < 0) return false;
    this.deadline += (1 + Math.floor(delta / period)) * period;
    return true;
  }
}
