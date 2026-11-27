export class MascotParticles {
  constructor(THREE, scene) {
    this.THREE = THREE;
    this.group = new THREE.Group();
    scene.add(this.group);
    this.geometry = new THREE.SphereGeometry(0.11, 10, 10);
    this.steam = [];
    this.jet = [];
    this.steamTimer = 0;
    this.jetTimer = 0;
  }

  get hasActive() {
    return this.steam.length > 0 || this.jet.length > 0;
  }

  updateSteam(delta, emitting, headBone, rootPos, rootScale, charWidthWorld) {
    const THREE = this.THREE;
    if (emitting) {
      this.steamTimer -= delta;
      if (this.steamTimer <= 0) {
        this.steamTimer = 0.065;
        const headWorld = new THREE.Vector3();
        if (headBone) headBone.getWorldPosition(headWorld);
        else headWorld.copy(rootPos).add(new THREE.Vector3(0, charWidthWorld * 1.6, 0));

        const side = (Math.random() < 0.5 ? -1 : 1) * (0.14 + Math.random() * 0.1);
        const mat = new THREE.MeshBasicMaterial({ color: 0xf4f4f8, transparent: true, opacity: 0.72, depthWrite: false });
        const mesh = new THREE.Mesh(this.geometry, mat);
        mesh.position.set(
          headWorld.x + side * rootScale.x * 1.4,
          headWorld.y + rootScale.y * 0.35,
          headWorld.z + (Math.random() - 0.5) * 0.08
        );
        const baseScale = Math.max(0.25, charWidthWorld * 0.28);
        mesh.scale.setScalar(baseScale);
        this.group.add(mesh);
        this.steam.push({
          mesh,
          vx: side * 0.35 + (Math.random() - 0.5) * 0.15,
          vy: 0.9 + Math.random() * 0.45,
          age: 0,
          life: 0.55 + Math.random() * 0.25,
          baseScale
        });
      }
    }
    this.stepList(this.steam, delta, 0.72, 1.8);
  }

  updateJetpack(delta, emitting, torsoBone, rootPos, rootScale, charWidthWorld) {
    const THREE = this.THREE;
    if (emitting) {
      this.jetTimer -= delta;
      if (this.jetTimer <= 0) {
        this.jetTimer = 0.025;
        const torsoWorld = new THREE.Vector3();
        if (torsoBone) torsoBone.getWorldPosition(torsoWorld);
        else torsoWorld.copy(rootPos).add(new THREE.Vector3(0, charWidthWorld * 0.9, 0));

        for (const side of [-1, 1]) {
          const isCore = Math.random() < 0.6;
          const color = isCore ? (Math.random() < 0.5 ? 0xff7b00 : 0xffdf4d) : 0xdbeafe;
          const mat = new THREE.MeshBasicMaterial({ color, transparent: true, opacity: 0.9, depthWrite: false });
          const mesh = new THREE.Mesh(this.geometry, mat);
          mesh.position.set(
            torsoWorld.x + side * rootScale.x * 0.75,
            torsoWorld.y - rootScale.y * 0.15,
            torsoWorld.z - rootScale.z * 0.8
          );
          const baseScale = Math.max(0.22, charWidthWorld * 0.24);
          mesh.scale.setScalar(baseScale);
          this.group.add(mesh);
          this.jet.push({
            mesh,
            vx: side * 0.12 + (Math.random() - 0.5) * 0.25,
            vy: -2.6 - Math.random() * 1.2,
            age: 0,
            life: 0.28 + Math.random() * 0.16,
            baseScale
          });
        }
      }
    }
    this.stepList(this.jet, delta, 0.9, 1.2);
  }

  stepList(list, delta, startOpacity, growFactor) {
    for (let i = list.length - 1; i >= 0; i--) {
      const p = list[i];
      p.age += delta;
      if (p.age >= p.life) {
        this.group.remove(p.mesh);
        p.mesh.material.dispose();
        list.splice(i, 1);
        continue;
      }
      const t = p.age / p.life;
      p.mesh.position.x += p.vx * delta;
      p.mesh.position.y += p.vy * delta;
      p.mesh.scale.setScalar(p.baseScale * (1 + t * growFactor));
      p.mesh.material.opacity = startOpacity * (1 - t);
    }
  }

  clear() {
    for (const p of this.steam) {
      this.group.remove(p.mesh);
      p.mesh.material.dispose();
    }
    for (const p of this.jet) {
      this.group.remove(p.mesh);
      p.mesh.material.dispose();
    }
    this.steam.length = 0;
    this.jet.length = 0;
  }

  dispose() {
    this.clear();
    this.geometry.dispose();
  }
}
