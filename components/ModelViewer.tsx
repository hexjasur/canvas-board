'use client';

import { useEffect, useRef, useState } from 'react';
import { AnimationMixer, PerspectiveCamera, Timer } from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { createRenderer, createStage, destroyRenderer, disposeModel, frameModel, loadModel, modelStats, posterFromCanvas } from '@/lib/model';
import { offerPoster } from '@/lib/posters';
import type { MediaItem } from '@/lib/types';
import { fileUrl } from '@/lib/urls';

type Status = { state: 'loading'; percent: number } | { state: 'ready'; triangles: number; animated: boolean } | { state: 'error'; message: string };

/** One live 3D model. Everything it allocates is released when it unmounts. */
export default function ModelViewer({ item }: { item: MediaItem }) {
  const host = useRef<HTMLDivElement>(null);
  const [status, setStatus] = useState<Status>({ state: 'loading', percent: 0 });
  const [rotate, setRotate] = useState(true);
  const [playing, setPlaying] = useState(true);
  const rotateRef = useRef(rotate);
  rotateRef.current = rotate;
  const playingRef = useRef(playing);
  playingRef.current = playing;
  const resetRef = useRef<() => void>(() => {});
  const url = fileUrl(item);

  useEffect(() => {
    const el = host.current!;
    const abort = new AbortController();
    let release = () => {};
    setStatus({ state: 'loading', percent: 0 });

    try {
      const renderer = createRenderer();
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
      el.appendChild(renderer.domElement);
      const stage = createStage(renderer);
      const camera = new PerspectiveCamera(35, 1);
      const controls = new OrbitControls(camera, renderer.domElement);
      controls.enableDamping = true;
      controls.autoRotateSpeed = 1.6;
      let dirty = true;
      const resize = new ResizeObserver(() => {
        const w = el.clientWidth || 1;
        const h = el.clientHeight || 1;
        renderer.setSize(w, h, false);
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
        dirty = true;
      });
      resize.observe(el);
      let free = () => {};
      release = () => {
        renderer.setAnimationLoop(null);
        resize.disconnect();
        controls.dispose();
        free();
        stage.dispose();
        destroyRenderer(renderer);
      };

      loadModel(url, renderer, {
        signal: abort.signal,
        size: item.size,
        onProgress: (f) => !abort.signal.aborted && setStatus({ state: 'loading', percent: Math.round(f * 100) }),
      })
        .then((gltf) => {
          if (abort.signal.aborted) return disposeModel(gltf.scene); // closed while parsing
          stage.scene.add(gltf.scene);
          const mixer = gltf.animations.length ? new AnimationMixer(gltf.scene) : null;
          if (mixer) mixer.clipAction(gltf.animations[0]).play();
          free = () => {
            mixer?.stopAllAction();
            disposeModel(gltf.scene);
          };
          const w = el.clientWidth || 1;
          const h = el.clientHeight || 1;
          camera.aspect = w / h;
          resetRef.current = () => {
            controls.target.copy(frameModel(camera, gltf.scene));
            controls.update();
            dirty = true;
          };
          resetRef.current();

          const timer = new Timer();
          let first = true;
          // draws only when something changed, so a still model costs nothing
          renderer.setAnimationLoop((time) => {
            timer.update(time);
            const delta = timer.getDelta();
            controls.autoRotate = rotateRef.current;
            const moved = controls.update(delta);
            const animating = !!mixer && playingRef.current;
            if (animating) mixer.update(delta);
            if (!moved && !animating && !dirty) return;
            dirty = false;
            renderer.render(stage.scene, camera);
            if (first) {
              first = false;
              // files too large for a background poster get one from this first view
              offerPoster(item, () => posterFromCanvas(renderer.domElement));
            }
          });
          setStatus({ state: 'ready', triangles: modelStats(gltf.scene).triangles, animated: !!mixer });
        })
        .catch((e) => {
          if (!abort.signal.aborted) {
            console.warn('model load failed', e);
            setStatus({ state: 'error', message: 'The file may be damaged or not a .glb model.' });
          }
        });
    } catch {
      setStatus({ state: 'error', message: 'WebGL is not available on this device.' });
    }

    return () => {
      abort.abort();
      release();
    };
  }, [url, item]);

  return (
    <div className="mv">
      <div ref={host} className="mvcanvas" />
      {status.state !== 'ready' && (
        <div className="mvmsg">{status.state === 'loading' ? `Loading model… ${status.percent}%` : `Can’t show this model. ${status.message}`}</div>
      )}
      {status.state === 'ready' && (
        <div className="mvbar">
          <button className={rotate ? 'on' : ''} onClick={() => setRotate((v) => !v)}>
            Auto-rotate
          </button>
          {status.animated && (
            <button className={playing ? 'on' : ''} onClick={() => setPlaying((v) => !v)}>
              Animation
            </button>
          )}
          <button onClick={() => resetRef.current()}>Reset view</button>
          <span>{status.triangles.toLocaleString()} triangles</span>
        </div>
      )}
    </div>
  );
}
