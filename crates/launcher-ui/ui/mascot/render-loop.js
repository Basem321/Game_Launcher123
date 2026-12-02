export class RenderLoop {
  constructor(onTick, onMetrics) {
    this.onTick = onTick;
    this.onMetrics = onMetrics;
    this.raf = 0;
    this.running = false;
    this.visible = !document.hidden;
    this.lastRafAt = 0;
    this.lastRenderAt = 0;
    this.accumulatedDelta = 0;
    this.tickCount = 0;
    this.rafDeltas = [];
    this.renderIntervals = [];
    this.refreshHz = 60;
    this.cadenceN = 1;
    this.fpsStart = performance.now();
    this.renderedFrames = 0;
  }

  start() {
    if (this.running || !this.visible) return;
    this.running = true;
    this.schedule();
  }

  stop() {
    this.running = false;
    if (this.raf) cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.lastRafAt = 0;
    this.lastRenderAt = 0;
    this.accumulatedDelta = 0;
  }

  setVisible(visible) {
    this.visible = visible;
    if (!visible) this.stop();
  }

  schedule() {
    if (!this.running || !this.visible || this.raf) return;
    this.raf = requestAnimationFrame(now => this.frame(now));
  }

  updateRefreshEstimate(rafDeltaMs) {
    if (rafDeltaMs < 2 || rafDeltaMs > 40) return;
    this.rafDeltas.push(rafDeltaMs);
    if (this.rafDeltas.length > 30) this.rafDeltas.shift();
    if (this.rafDeltas.length < 6) return;

    const sorted = [...this.rafDeltas].sort((a, b) => a - b);
    const median = sorted[Math.floor(sorted.length / 2)];
    this.refreshHz = Math.max(30, Math.min(360, 1000 / median));
    this.cadenceN = Math.max(1, Math.round(this.refreshHz / 60));
  }

  computePacingStats() {
    const samples = this.renderIntervals;
    if (samples.length === 0) return { meanMs: 0, stdDevMs: 0, sampleCount: 0 };
    const mean = samples.reduce((acc, v) => acc + v, 0) / samples.length;
    const variance = samples.reduce((acc, v) => acc + (v - mean) * (v - mean), 0) / samples.length;
    return {
      meanMs: mean,
      stdDevMs: Math.sqrt(variance),
      sampleCount: samples.length
    };
  }

  frame(now) {
    this.raf = 0;
    if (!this.running || !this.visible) return;

    if (this.lastRafAt > 0) {
      const rafDeltaMs = now - this.lastRafAt;
      this.updateRefreshEstimate(rafDeltaMs);
      this.accumulatedDelta += Math.min(0.1, rafDeltaMs / 1000);
    }
    this.lastRafAt = now;
    this.tickCount++;

    const shouldRender = this.tickCount === 1 || (this.tickCount % this.cadenceN) === 0;
    if (!shouldRender) {
      this.schedule();
      return;
    }

    const delta = Math.min(0.1, this.accumulatedDelta);
    this.accumulatedDelta = 0;

    if (this.lastRenderAt > 0) {
      this.renderIntervals.push(now - this.lastRenderAt);
      if (this.renderIntervals.length > 120) this.renderIntervals.shift();
    }
    this.lastRenderAt = now;

    const keepRunning = this.onTick(delta, now);
    this.renderedFrames++;

    const metricElapsed = now - this.fpsStart;
    if (metricElapsed >= 1000) {
      const fps = this.renderedFrames * 1000 / metricElapsed;
      const stats = this.computePacingStats();
      this.onMetrics?.({
        fps,
        refreshHz: this.refreshHz,
        cadenceN: this.cadenceN,
        meanMs: stats.meanMs,
        stdDevMs: stats.stdDevMs
      });
      this.renderedFrames = 0;
      this.fpsStart = now;
    }

    if (keepRunning && this.running) this.schedule();
    else if (!keepRunning) this.stop();
  }
}
