export class AngryBehavior {
  constructor(scene, player, onEvent) {
    this.scene = scene;
    this.player = player;
    this.onEvent = onEvent;
    this.state = null;
  }

  get active() {
    return this.state !== null;
  }

  start(stepState) {
    if (this.state || !stepState) return false;
    if (stepState.step !== 'enter' && stepState.step !== 'reach') return false;

    const snap = this.player.getSnapshotState();
    this.player.play('no', { loop: true, timeScale: 1.2, returnToIdle: false });

    this.state = {
      phase: 'babble',
      elapsed: 0,
      savedStep: stepState.step,
      savedTime: snap.time,
      savedScale: snap.timeScale
    };

    this.scene.setMorph(this.scene.definition.morphTargets?.angry, 1.0);
    this.scene.postBounds(false);
    this.onEvent('angry');
    return true;
  }

  interrupt(stepState) {
    if (!this.state) return false;
    this.finish(stepState);
    return true;
  }

  update(delta, stepState) {
    const s = this.state;
    if (!s) return false;

    s.elapsed += delta;
    const t = s.elapsed;

    // 0.00 - 0.90s: angry babble, red tint, steam
    // 0.90 - 2.40s: face user, point index finger, taunt event
    // 2.40 - 2.70s: recover & resume walk
    if (t < 0.9) {
      this.player.update(delta);
      this.scene.setAngryTint(Math.min(1, t / 0.18));
      this.scene.updateSteam(delta, true);
      return true;
    }

    if (t < 2.4) {
      if (s.phase === 'babble') {
        s.phase = 'point';
        this.player.play('idle', { loop: true, timeScale: 1.0, returnToIdle: false });
        this.onEvent('taunt');
      }
      this.player.update(delta);
      const localT = t - 0.9;
      this.scene.setYaw(1, false);
      this.scene.setAngryTint(1);
      this.scene.applyPointingPose(Math.min(1, localT / 0.2), localT);
      this.scene.updateSteam(delta, true);
      return true;
    }

    if (t < 2.7) {
      s.phase = 'recover';
      this.player.update(delta);
      const recT = (t - 2.4) / 0.3;
      this.scene.setYaw(1 - recT, false);
      this.scene.setAngryTint(1 - recT);
      this.scene.setMorph(this.scene.definition.morphTargets?.angry, 1 - recT);
      this.scene.applyPointingPose(1 - recT, t - 0.9);
      this.scene.updateSteam(delta, false);
      return true;
    }

    this.finish(stepState);
    return true;
  }

  finish(stepState) {
    const s = this.state;
    if (!s) return;
    this.state = null;
    this.scene.setYaw(0, false);
    this.scene.setAngryTint(0);
    this.scene.setMorph(this.scene.definition.morphTargets?.angry, 0);
    this.scene.updateSteam(0, false);

    if (stepState && (stepState.step === 'enter' || stepState.step === 'reach')) {
      const clipKey = this.scene.definition.steps[stepState.step];
      this.player.play(clipKey, {
        loop: true,
        timeScale: s.savedScale,
        startTime: s.savedTime,
        returnToIdle: false
      });
      this.scene.postBounds(true);
    }
  }

  clear() {
    this.state = null;
  }
}
