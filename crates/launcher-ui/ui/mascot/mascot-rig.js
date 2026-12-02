export function collectRig(model) {
  const morphs = [];
  const materialStates = new Map();
  const bones = {};
  const boneNames = new Set([
    'Torso', 'Head', 'UpperArm.R', 'LowerArm.R', 'Palm1.R',
    'Index.R', 'Index2.R', 'Index2.R_end',
    'Middle1.R', 'Middle2.R', 'Ring1.R', 'Ring2.R', 'Thumb.R', 'Thumb2.R'
  ]);

  model.traverse(object => {
    if (object.name && boneNames.has(object.name) && !bones[object.name]) {
      bones[object.name] = object;
    }
    if (!object.isMesh) return;
    if (object.morphTargetDictionary) morphs.push(object);
    const materials = Array.isArray(object.material) ? object.material : [object.material];
    for (const material of materials) {
      if (!material || materialStates.has(material)) continue;
      materialStates.set(material, {
        opacity: material.opacity,
        transparent: material.transparent,
        color: material.color ? material.color.clone() : null,
        emissive: material.emissive ? material.emissive.clone() : null
      });
    }
  });

  return { morphs, materialStates, bones };
}

function alignBoneTowardWorld(THREE, bone, childBone, targetWorldDir, strength) {
  if (!bone || !childBone || strength <= 0.001) return;
  const p0 = new THREE.Vector3();
  const p1 = new THREE.Vector3();
  bone.getWorldPosition(p0);
  childBone.getWorldPosition(p1);
  const currentWorldDir = p1.sub(p0);
  if (currentWorldDir.lengthSq() < 1e-8) return;
  currentWorldDir.normalize();

  const deltaWorldQuat = new THREE.Quaternion().setFromUnitVectors(currentWorldDir, targetWorldDir.clone().normalize());
  const parentWorldQuat = new THREE.Quaternion();
  if (bone.parent) bone.parent.getWorldQuaternion(parentWorldQuat);
  const currentWorldQuat = new THREE.Quaternion();
  bone.getWorldQuaternion(currentWorldQuat);
  const targetLocalQuat = parentWorldQuat.invert().multiply(deltaWorldQuat.multiply(currentWorldQuat));
  bone.quaternion.slerp(targetLocalQuat, strength);
  bone.updateMatrixWorld(true);
}

export function applyPointingPose(THREE, root, bones, strength, elapsed) {
  if (strength <= 0.001) return;
  root.updateMatrixWorld(true);
  const wagX = Math.sin(elapsed * 10) * 0.1;
  const wagY = Math.sin(elapsed * 5) * 0.05;
  alignBoneTowardWorld(THREE, bones['UpperArm.R'], bones['LowerArm.R'], new THREE.Vector3(0.32, 0.05, 0.94), strength);
  alignBoneTowardWorld(THREE, bones['LowerArm.R'], bones['Palm1.R'], new THREE.Vector3(0.22 + wagX * 0.4, 0.28 + wagY, 0.94), strength);
  alignBoneTowardWorld(THREE, bones['Index.R'], bones['Index2.R'], new THREE.Vector3(0.16 + wagX * 0.6, 0.30 + wagY, 0.94), strength);
  alignBoneTowardWorld(THREE, bones['Index2.R'], bones['Index2.R_end'], new THREE.Vector3(0.16 + wagX * 0.6, 0.30 + wagY, 0.94), strength);
  for (const name of ['Middle1.R', 'Middle2.R', 'Ring1.R', 'Ring2.R', 'Thumb.R', 'Thumb2.R']) {
    const b = bones[name];
    if (b) b.rotation.z += 1.35 * strength;
  }
}

export function disposeSceneResources(scene, renderer, materialStates) {
  const geometries = new Set();
  const materials = new Set(materialStates.keys());
  const textures = new Set();
  const collectTexture = v => { if (v?.isTexture) textures.add(v); else if (Array.isArray(v)) v.forEach(collectTexture); };
  scene.traverse(obj => {
    if (obj.geometry) geometries.add(obj.geometry);
    const list = Array.isArray(obj.material) ? obj.material : [obj.material];
    for (const m of list) {
      if (!m) continue;
      materials.add(m);
      Object.values(m).forEach(collectTexture);
      Object.values(m.uniforms || {}).forEach(u => collectTexture(u?.value));
    }
    obj.skeleton?.dispose?.();
  });
  textures.forEach(t => t.dispose());
  materials.forEach(m => m.dispose());
  geometries.forEach(g => g.dispose());
  renderer.renderLists.dispose();
  renderer.dispose();
  renderer.forceContextLoss();
  renderer.domElement.width = renderer.domElement.height = 1;
}
