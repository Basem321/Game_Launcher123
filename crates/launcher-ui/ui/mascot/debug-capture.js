export function captureStepSnapshot(host, active) {
  if (!active || active.captureSent || active.aborting) return;
  const step = active.step;
  if (!['enter', 'push', 'wait', 'react', 'exit'].includes(step)) return;

  const captureAt = step === 'push'
    ? (Number(host.definition.timing?.pushImpactSeconds) || 0.2)
    : (step === 'enter' || step === 'exit' ? 0.2 : 0);
  if (active.elapsed < captureAt) return;

  const original = { ...host.screenPosition };
  const target = host.targetFor(step === 'exit' ? 'wait' : step);
  host.screenPosition = target;
  host.updateShadowAndPosition();
  host.renderer.render(host.scene, host.camera);
  active.captureSent = true;
  window.chrome?.webview?.postMessage({
    type: 'mascot.snapshot',
    name: step,
    dataUrl: host.renderer.domElement.toDataURL('image/png')
  });
  host.screenPosition = original;
  host.updateShadowAndPosition();
}
