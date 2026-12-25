/**
 * Everything that needs three.js. Import this file only dynamically
 * (`await import('@/lib/model')`): a folder without 3D models never loads it.
 */
import * as THREE from 'three';
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js';
import { DRACOLoader } from 'three/examples/jsm/loaders/DRACOLoader.js';
import { GLTFLoader, type GLTF } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { KTX2Loader } from 'three/examples/jsm/loaders/KTX2Loader.js';
import { MeshoptDecoder } from 'three/examples/jsm/libs/meshopt_decoder.module.js';

/** Fetches and parses a .glb. Draco, Meshopt and KTX2 compression are supported. */
export async function loadModel(
  url: string,
  renderer: THREE.WebGLRenderer,
  opts: { signal?: AbortSignal; size?: number; onProgress?: (fraction: number) => void } = {},
): Promise<GLTF> {
  const res = await fetch(url, { signal: opts.signal });
  if (!res.ok || !res.body) throw new Error(`Could not read the file (${res.status})`);
  const total = Number(res.headers.get('content-length')) || opts.size || 0;
  const reader = res.body.getReader();
  const chunks: Uint8Array<ArrayBuffer>[] = [];
  let got = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    chunks.push(value as Uint8Array<ArrayBuffer>);
    got += value.length;
    if (total) opts.onProgress?.(Math.min(1, got / total));
  }
  const data = await new Blob(chunks).arrayBuffer();

  const draco = new DRACOLoader();
  const ktx2 = new KTX2Loader().detectSupport(renderer);
  try {
    const loader = new GLTFLoader().setDRACOLoader(draco).setKTX2Loader(ktx2).setMeshoptDecoder(MeshoptDecoder);
    return await loader.parseAsync(data, '');
  } finally {
    // both keep web workers alive until disposed
    draco.dispose();
    ktx2.dispose();
  }
}

/** Frees the GPU memory and decoded images held by a loaded model. */
export function disposeModel(root: THREE.Object3D) {
  const textures = new Set<THREE.Texture>();
  root.traverse((o) => {
    const mesh = o as THREE.Mesh & { skeleton?: THREE.Skeleton };
    mesh.geometry?.dispose();
    mesh.skeleton?.dispose();
    const materials = Array.isArray(mesh.material) ? mesh.material : mesh.material ? [mesh.material] : [];
    for (const m of materials) {
      for (const v of Object.values(m)) if (v instanceof THREE.Texture) textures.add(v);
      m.dispose();
    }
  });
  for (const t of textures) {
    (t.source.data as { close?: () => void } | null)?.close?.(); // ImageBitmap
    t.dispose();
  }
}

export function createRenderer(): THREE.WebGLRenderer {
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  return renderer;
}

/** A renderer keeps its WebGL context until it is lost on purpose; browsers allow only a few. */
export function destroyRenderer(renderer: THREE.WebGLRenderer) {
  renderer.dispose();
  renderer.forceContextLoss();
  renderer.domElement.remove();
}

/** Scene with soft studio lighting, so PBR materials look right without any lights in the file. */
export function createStage(renderer: THREE.WebGLRenderer) {
  const scene = new THREE.Scene();
  const pmrem = new THREE.PMREMGenerator(renderer);
  const room = new RoomEnvironment();
  const env = pmrem.fromScene(room, 0.04);
  scene.environment = env.texture;
  room.dispose();
  pmrem.dispose();
  return { scene, dispose: () => env.dispose() };
}

/** Points the camera at the whole model from a three-quarter angle. Returns the centre. */
export function frameModel(camera: THREE.PerspectiveCamera, model: THREE.Object3D): THREE.Vector3 {
  const box = new THREE.Box3().setFromObject(model);
  const sphere = box.getBoundingSphere(new THREE.Sphere());
  const radius = sphere.radius || 1;
  const half = THREE.MathUtils.degToRad(camera.fov / 2);
  const fit = Math.atan(Math.tan(half) * Math.min(1, camera.aspect));
  const distance = (radius / Math.sin(fit)) * 1.05;
  camera.position.copy(new THREE.Vector3(0.6, 0.35, 1).normalize().multiplyScalar(distance).add(sphere.center));
  camera.near = distance / 100;
  camera.far = distance * 100;
  camera.lookAt(sphere.center);
  camera.updateProjectionMatrix();
  return sphere.center;
}

export function modelStats(root: THREE.Object3D) {
  let triangles = 0;
  root.traverse((o) => {
    const mesh = o as THREE.InstancedMesh;
    const g = mesh.isMesh ? mesh.geometry : null;
    if (!g) return;
    const n = g.index ? g.index.count : (g.attributes.position?.count ?? 0);
    triangles += (n / 3) * (mesh.isInstancedMesh ? mesh.count : 1);
  });
  return { triangles: Math.round(triangles) };
}

export const canvasBlob = (canvas: HTMLCanvasElement) =>
  new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/webp', 0.85));

/* ---- posters: one hidden renderer, reused while the queue has work ---- */

const POSTER_PX = 384;
let poster: { renderer: THREE.WebGLRenderer; stage: ReturnType<typeof createStage> } | null = null;

export async function renderModelPoster(url: string): Promise<Blob | null> {
  if (!poster) {
    const renderer = createRenderer();
    renderer.setSize(POSTER_PX, POSTER_PX, false);
    poster = { renderer, stage: createStage(renderer) };
  }
  const { renderer, stage } = poster;
  const gltf = await loadModel(url, renderer);
  try {
    stage.scene.add(gltf.scene);
    const camera = new THREE.PerspectiveCamera(35, 1);
    frameModel(camera, gltf.scene);
    renderer.render(stage.scene, camera);
    return await canvasBlob(renderer.domElement); // same task as render(): the buffer is still there
  } finally {
    stage.scene.remove(gltf.scene);
    disposeModel(gltf.scene);
  }
}

export function releasePosterRenderer() {
  if (!poster) return;
  poster.stage.dispose();
  destroyRenderer(poster.renderer);
  poster = null;
}

/** Poster from what the viewer has just drawn: the centre square, scaled down. */
export function posterFromCanvas(source: HTMLCanvasElement) {
  const side = Math.min(source.width, source.height);
  const out = document.createElement('canvas');
  out.width = out.height = Math.min(POSTER_PX, side);
  // drawImage must run in the same task as the render, so it is not awaited for
  out.getContext('2d')!.drawImage(source, (source.width - side) / 2, (source.height - side) / 2, side, side, 0, 0, out.width, out.height);
  return canvasBlob(out);
}
