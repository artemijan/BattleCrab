// The Battle Crab for a web page: battle-crab.glb (idle, sword, shield) and the sword's +16 enchant glow, simulated as the game does
// (LineageEffect.enchant15_004t and enchant_radiance: UParticleEmitter spawn / update, added in gamma space). Needs "three".
//   const crab = createBattleCrab(element, { url: "/battle-crab.glb" });   ...   crab.dispose();
// The canvas is transparent; the glow shows on dark and light pages.
import * as THREE from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { GLOW } from "./glow-data";

export interface BattleCrabOptions {
  url: string;
  /** Draw the +16 glow (default true). */
  glow?: boolean;
  /** Glow size: 1 fits the blade (default), 1.6 is the size the game gives an NPC this big. */
  glowScale?: number;
  /** The server room picture (ROOM): the crab stands on its platform and the view rises over it as the page scrolls down. */
  room?: string;
  /** Starting turn in degrees; 0 looks at the viewer, -30 shows sword and shield (default). */
  angle?: number;
  /** Let the visitor turn the model by dragging (default true). */
  drag?: boolean;
  onReady?: () => void;
  onError?: (error: unknown) => void;
}
export interface BattleCrab {
  dispose(): void;
}

type V3 = [number, number, number];
type Range = readonly [number, number];
interface Emitter {
  mesh?: "ray";
  tex: "flow" | "spark" | "star" | "ray";
  grid?: number;
  /** a fixed random frame out of [from, to); else all frames play over the life, cross-faded */
  frames?: Range;
  /** along the flight direction (PTDU_Up) instead of facing the viewer */
  along?: boolean;
  max: number;
  rate: number;
  life: number;
  offset?: V3;
  box?: readonly [Range, Range, Range];
  velocity?: Range;
  accel?: number;
  loss?: number;
  revolve?: number;
  size: readonly [Range, Range];
  uniform?: boolean;
  sizeKeys?: readonly Range[];
  sizeRepeats?: number;
  colors: readonly (readonly [number, number, number, number])[];
  colorRepeats?: number;
  tint?: V3;
  opacity?: number;
  fadeIn: number;
  fadeOut: number;
  spin?: Range;
  spinReverse?: V3;
}

// enchant15_004t's four emitters; x runs along the blade, in game units
const EMITTERS: Emitter[] = [
  {
    tex: "flow",
    grid: 4,
    frames: [0, 15],
    along: true,
    max: 20,
    rate: 16,
    life: 1,
    offset: [9, 0, 0],
    box: [
      [-1.128, 13.6],
      [-0.6, 0.6],
      [-0.6, 0.6],
    ],
    velocity: [6, 12],
    accel: 6.4,
    loss: 1,
    size: [
      [1, 1],
      [2.4, 6],
    ],
    sizeKeys: [
      [0, 2],
      [1, 1],
    ],
    colors: [
      [0, 255, 128, 64],
      [1, 232, 192, 87],
    ],
    opacity: 0.5,
    fadeIn: 0.37,
    fadeOut: 0.49,
  },
  {
    tex: "spark",
    grid: 4,
    max: 20,
    rate: 10,
    life: 1.5,
    offset: [10, 0, 0],
    box: [
      [-13, 13],
      [-4, 4],
      [0, 0],
    ],
    velocity: [50, 50],
    loss: 8,
    revolve: 0.5,
    size: [
      [0.5, 1.5],
      [0.5, 1.5],
    ],
    uniform: true,
    colors: [
      [0, 255, 255, 255],
      [0.4964, 128, 128, 128],
      [1, 255, 255, 255],
    ],
    colorRepeats: 20,
    tint: [1, 1, 0.77],
    fadeIn: 0.315,
    fadeOut: 1.2,
    spin: [0, 0.1],
  },
  {
    tex: "star",
    grid: 2,
    frames: [1, 3],
    max: 3,
    rate: 10,
    life: 1,
    size: [
      [6, 8],
      [6, 8],
    ],
    uniform: true,
    sizeKeys: [
      [0, 1.5],
      [0.5, 1],
      [1, 1.5],
    ],
    sizeRepeats: 5,
    colors: [
      [0, 255, 128, 64],
      [1, 255, 0, 0],
    ],
    colorRepeats: 10,
    opacity: 0.5,
    fadeIn: 0.3,
    fadeOut: 0.4,
    spin: [0.1, 0.2],
    spinReverse: [1, 0.5, 0.5],
  },
  {
    mesh: "ray",
    tex: "ray",
    max: 5,
    rate: 5,
    life: 1.5,
    size: [
      [0.06, 0.08],
      [0.06, 0.08],
    ],
    uniform: true,
    sizeKeys: [
      [0, 1],
      [0.2, 0.8],
      [0.36, 1.2],
      [0.59, 0.8],
      [1, 1],
    ],
    sizeRepeats: 3,
    colors: [
      [0, 249, 168, 70],
      [1, 255, 128, 0],
    ],
    colorRepeats: 10,
    tint: [1, 0.5, 0.5],
    opacity: 0.3,
    fadeIn: 0.4,
    fadeOut: 0.8,
    spin: [0, 0.04],
    spinReverse: [0.5, 0.5, 0],
  },
];
// the Damascus Sword's own numbers (Data/Fx/WeaponEnchant.json, weapon 79) and its grade's radiance colours at +16
const SWORD = { offset: 1, scale: 1.2, shellOffset: 13, shell: [1.4, 0.8, 0.8] as V3 };
const SHELL = {
  colors: [
    [0, 210, 0, 0],
    [0.5, 188, 0, 0],
    [1, 210, 0, 0],
  ] as const,
  opacity: 0.9,
  life: 2,
};

const rand = ([a, b]: Range) => a + Math.random() * (b - a);
/** A keyed value at t (0..1, repeated); before the first key it runs from `first`. */
function keyed(
  keys: readonly (readonly number[])[],
  t: number,
  repeats: number,
  i: number,
  first: number,
) {
  const f = ((repeats + 1) * t) % 1;
  for (let k = 0; k < keys.length; k++) {
    const key = keys[k] as readonly number[];
    const time = key[0] as number;
    if (f > time) continue;
    const prev = k ? keys[k - 1] : undefined;
    const t0 = prev ? (prev[0] as number) : 0;
    const v0 = prev ? (prev[i] as number) : first;
    return time === 0
      ? (key[i] as number)
      : v0 + ((key[i] as number) - v0) * ((f - t0) / (time - t0));
  }
  return first;
}

class Particle {
  live = false;
  time = 0;
  frame = 0;
  pos = new THREE.Vector3();
  dir = new THREE.Vector3(1, 0, 0);
  vel = new THREE.Vector3();
  size = [0, 0];
  scale = 1;
  color = [0, 0, 0];
  startSpin: V3 = [0, 0, 0];
  spin: V3 = [0, 0, 0];
}

const VERT = `attribute vec3 tint; attribute vec3 uvb; varying vec2 a; varying vec3 b; varying vec3 c;
void main() { a = uv; b = uvb; c = tint; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }`;
const FRAG = `uniform sampler2D map; varying vec2 a; varying vec3 b; varying vec3 c;
void main() { vec3 g = mix(texture2D(map, a).rgb, texture2D(map, b.xy).rgb, b.z) * c; gl_FragColor = vec4(g, max(g.r, max(g.g, g.b))); }`;
const MESH_VERT =
  "varying vec2 a; void main() { a = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }";
const MESH_FRAG =
  "uniform sampler2D map; uniform vec3 tint; varying vec2 a; void main() { vec3 g = texture2D(map, a).rgb * tint; gl_FragColor = vec4(g, max(g.r, max(g.g, g.b))); }";
// the shell: the view-space reflection per vertex, looked up in the original's cube (a table over the angle to the viewer)
const SHELL_VERT = `varying vec3 r; void main() { vec4 p = modelViewMatrix * vec4(position, 1.0);
r = reflect(normalize(p.xyz), normalize(normalMatrix * normal)); gl_Position = projectionMatrix * p; }`;
const SHELL_FRAG = `uniform float table[17]; uniform vec3 tint; varying vec3 r;
void main() { float x = clamp(normalize(r).z, 0.0, 1.0) * 16.0, v = table[16];
for (int i = 0; i < 16; i++) if (x >= float(i) && x < float(i + 1)) v = mix(table[i], table[i + 1], x - float(i));
vec3 g = v * smoothstep(-0.35, 0.0, normalize(r).z) * tint; gl_FragColor = vec4(g, max(g.r, max(g.g, g.b))); }`;

/** ONE / ONE on the gamma values, as the game's 8-bit frame buffer. The canvas alpha takes the glow's brightness, so it shows on light pages too. */
function additive(
  vertexShader: string,
  fragmentShader: string,
  uniforms: Record<string, THREE.IUniform>,
  side: THREE.Side,
) {
  return new THREE.ShaderMaterial({
    vertexShader,
    fragmentShader,
    uniforms,
    side,
    transparent: true,
    depthWrite: false,
    toneMapped: false,
    blending: THREE.CustomBlending,
    blendEquation: THREE.AddEquation,
    blendSrc: THREE.OneFactor,
    blendDst: THREE.OneFactor,
    blendSrcAlpha: THREE.OneFactor,
    blendDstAlpha: THREE.OneMinusSrcAlphaFactor,
  });
}
function geometryOf(d: { p: number[]; n: number[]; uv: number[]; i: number[] }) {
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.Float32BufferAttribute(d.p, 3));
  g.setAttribute("normal", new THREE.Float32BufferAttribute(d.n, 3));
  g.setAttribute("uv", new THREE.Float32BufferAttribute(d.uv, 2));
  g.setIndex(d.i);
  return g;
}

class EmitterView {
  readonly object = new THREE.Group();
  private readonly parts: Particle[];
  private index = 0;
  private active = 0;
  private left = 0;
  private readonly quads?: THREE.BufferGeometry;
  private readonly meshes: THREE.Mesh<THREE.BufferGeometry, THREE.ShaderMaterial>[] = [];

  constructor(
    private readonly e: Emitter,
    private readonly s: number,
    map: THREE.Texture,
  ) {
    this.parts = Array.from({ length: e.max }, () => new Particle());
    if (e.mesh) {
      const g = geometryOf(GLOW.mesh[e.mesh]);
      for (let i = 0; i < e.max; i++) {
        const m = new THREE.Mesh(
          g,
          additive(
            MESH_VERT,
            MESH_FRAG,
            { map: { value: map }, tint: { value: new THREE.Vector3() } },
            THREE.DoubleSide,
          ),
        );
        m.rotation.order = "ZYX";
        this.meshes.push(m);
        this.object.add(m);
      }
    } else {
      const g = new THREE.BufferGeometry();
      for (const [n, k] of [
        ["position", 3],
        ["tint", 3],
        ["uv", 2],
        ["uvb", 3],
      ] as const)
        g.setAttribute(
          n,
          new THREE.BufferAttribute(new Float32Array(e.max * 4 * k), k).setUsage(
            THREE.DynamicDrawUsage,
          ),
        );
      g.setIndex(
        Array.from({ length: e.max }, (_, i) => [0, 1, 2, 2, 1, 3].map((k) => i * 4 + k)).flat(),
      );
      this.quads = g;
      const m = new THREE.Mesh(g, additive(VERT, FRAG, { map: { value: map } }, THREE.DoubleSide));
      m.frustumCulled = false;
      this.object.add(m);
    }
  }

  private spawn(p: Particle, at: number) {
    const e = this.e;
    const s = this.s;
    const o = e.offset ?? [0, 0, 0];
    const box = e.box ?? [
      [0, 0],
      [0, 0],
      [0, 0],
    ];
    p.live = true;
    p.time = at % e.life;
    p.pos.set(o[0] * s + rand(box[0]), o[1] * s + rand(box[1]), o[2] * s + rand(box[2]));
    p.vel.set(e.velocity ? rand(e.velocity) * s : 0, 0, 0);
    p.vel.x += (e.accel ?? 0) * p.time;
    p.pos.addScaledVector(p.vel, p.time);
    const k = s * SWORD.scale;
    const x = rand(e.size[0]) * k;
    p.size = [x, e.uniform ? x : rand(e.size[1]) * k];
    const rev = e.spinReverse ?? [0.5, 0.5, 0.5];
    for (let i = 0; i < 3; i++) {
      const on = e.spin && (i === 0 || e.mesh);
      p.startSpin[i] = on ? Math.random() : 0;
      p.spin[i] = on && e.spin ? rand(e.spin) * (Math.random() < (rev[i] as number) ? -1 : 1) : 0;
    }
    p.frame = e.frames ? Math.floor(rand(e.frames)) : -1;
  }

  step(dt: number) {
    const e = this.e;
    if (this.active < e.max) {
      const n = e.rate * dt + this.left;
      this.left = n % 1;
      for (let i = 0; i < Math.floor(n); i++) {
        this.spawn(this.parts[this.index] as Particle, 0);
        this.index++;
        this.active = Math.max(this.active, this.index);
        this.index %= e.max;
      }
    }
    for (const p of this.parts) {
      if (!p.live) continue;
      p.time += dt;
      if (p.time > e.life) this.spawn(p, p.time - e.life);
      else {
        p.vel.x += (e.accel ?? 0) * dt;
        const { x, y, z } = p.pos;
        p.pos.addScaledVector(p.vel, dt);
        if (e.revolve) p.pos.applyAxisAngle(X, e.revolve * dt * Math.PI * 2);
        p.dir.set(p.pos.x - x, p.pos.y - y, p.pos.z - z).normalize();
      }
      p.vel.multiplyScalar(Math.max(0, 1 - (e.loss ?? 0) * dt));
      const t = p.time / e.life;
      p.scale = e.sizeKeys ? keyed(e.sizeKeys, t, e.sizeRepeats ?? 0, 1, 1) : 1;
      const fade =
        p.time > e.fadeOut
          ? (p.time - e.fadeOut) / (e.life - e.fadeOut)
          : p.time < e.fadeIn
            ? 1 - p.time / e.fadeIn
            : 0;
      for (let i = 0; i < 3; i++)
        p.color[i] =
          Math.max(
            0,
            (keyed(e.colors, t, e.colorRepeats ?? 0, i + 1, 255) / 255) * (e.tint?.[i] ?? 1) - fade,
          ) * (e.opacity ?? 1);
    }
  }

  /** right, up: the viewer's axes and eye: the viewer's place, in the sword's space */
  draw(right: THREE.Vector3, up: THREE.Vector3, eye: THREE.Vector3) {
    const e = this.e;
    if (!this.quads) {
      this.meshes.forEach((m, i) => {
        const p = this.parts[i] as Particle;
        m.visible = p.live;
        if (!p.live) return;
        const a = (k: number) =>
          ((p.startSpin[k] as number) + (p.spin[k] as number) * p.time) * Math.PI * 2;
        m.rotation.set(a(2), a(1), a(0));
        m.scale.setScalar((p.size[0] as number) * p.scale);
        m.position.copy(p.pos);
        (m.material.uniforms.tint as THREE.IUniform<THREE.Vector3>).value.fromArray(p.color);
      });
      return;
    }
    const at = (n: string) => this.quads?.getAttribute(n) as THREE.BufferAttribute;
    const [pos, tint, uv, uvb] = [at("position"), at("tint"), at("uv"), at("uvb")];
    const grid = e.grid ?? 1;
    const total = grid * grid;
    this.parts.forEach((p, i) => {
      const sx = p.live ? (p.size[0] as number) * p.scale : 0;
      const sy = p.live ? (p.size[1] as number) * p.scale : 0;
      if (e.along) {
        A.copy(p.dir).multiplyScalar(sy);
        B.subVectors(p.pos, eye).crossVectors(p.dir, B).normalize().multiplyScalar(sx);
      } else {
        const w = (p.startSpin[0] + p.spin[0] * p.time) * Math.PI * 2;
        A.copy(up)
          .multiplyScalar(Math.cos(w) * sx)
          .addScaledVector(right, Math.sin(w) * sx);
        B.copy(right)
          .multiplyScalar(Math.cos(w) * sx)
          .addScaledVector(up, -Math.sin(w) * sx);
      }
      const t = Math.min((p.time / e.life) * total, total - 1e-4);
      const last = total - 1;
      const f = p.frame >= 0 ? p.frame : Math.min(Math.floor((p.time / e.life) * last), last);
      const n = p.frame >= 0 ? f : Math.min(f + 1, last);
      for (let k = 0; k < 4; k++) {
        const bx = k & 1;
        const ay = k >> 1;
        C.copy(p.pos)
          .addScaledVector(A, ay * 2 - 1)
          .addScaledVector(B, bx * 2 - 1);
        pos.setXYZ(i * 4 + k, C.x, C.y, C.z);
        tint.setXYZ(i * 4 + k, p.color[0] as number, p.color[1] as number, p.color[2] as number);
        uv.setXY(i * 4 + k, (Math.floor(f / grid) + bx) / grid, ((f % grid) + 1 - ay) / grid);
        uvb.setXYZ(
          i * 4 + k,
          (Math.floor(n / grid) + bx) / grid,
          ((n % grid) + 1 - ay) / grid,
          p.frame >= 0 ? 0 : t % 1,
        );
      }
    });
    for (const x of [pos, tint, uv, uvb]) x.needsUpdate = true;
  }
}
const X = new THREE.Vector3(1, 0, 0);
const A = new THREE.Vector3();
const B = new THREE.Vector3();
const C = new THREE.Vector3();

/** The glow, to be added to the sword's bone: game units and axes (x along the blade, z up). */
class SwordGlow {
  readonly object = new THREE.Group();
  private readonly views: EmitterView[];
  private readonly shell: THREE.Mesh<THREE.BufferGeometry, THREE.ShaderMaterial>;
  private time = 0;
  private readonly right = new THREE.Vector3();
  private readonly up = new THREE.Vector3();
  private readonly eye = new THREE.Vector3();
  private readonly inverse = new THREE.Matrix4();

  constructor(s: number, maps: Record<Emitter["tex"], THREE.Texture>) {
    this.object.matrixAutoUpdate = false;
    this.object.matrix.set(0.01, 0, 0, 0, 0, 0, 0.01, 0, 0, 0.01, 0, 0, 0, 0, 0, 1);
    this.views = EMITTERS.map((e) => new EmitterView(e, s, maps[e.tex]));
    this.views.forEach((v, i) => {
      v.object.position.x = SWORD.offset * s;
      v.object.traverse((o) => {
        o.renderOrder = i + 1;
      });
      this.object.add(v.object);
    });
    this.shell = new THREE.Mesh(
      geometryOf(GLOW.mesh.shell),
      additive(
        SHELL_VERT,
        SHELL_FRAG,
        { table: { value: GLOW.shell }, tint: { value: new THREE.Vector3() } },
        THREE.FrontSide,
      ),
    );
    this.shell.position.x = SWORD.shellOffset * SWORD.shell[0] * s;
    this.shell.scale.set(SWORD.shell[0] * s, SWORD.shell[1] * s, SWORD.shell[2] * s);
    this.shell.renderOrder = EMITTERS.length + 1;
    this.object.add(this.shell);
    for (let i = 0; i < 90; i++) this.step(1 / 30); // already burning when it appears
  }

  step(dt: number) {
    this.time += dt;
    for (const v of this.views) v.step(dt);
    const t = (this.time % SHELL.life) / SHELL.life;
    (this.shell.material.uniforms.tint as THREE.IUniform<THREE.Vector3>).value.fromArray(
      [1, 2, 3].map((i) => (keyed(SHELL.colors, t, 0, i, 255) / 255) * SHELL.opacity),
    );
  }

  draw(camera: THREE.Camera) {
    this.inverse.copy(this.object.matrixWorld).invert();
    this.right.setFromMatrixColumn(camera.matrixWorld, 0).transformDirection(this.inverse);
    this.up.setFromMatrixColumn(camera.matrixWorld, 1).transformDirection(this.inverse);
    this.eye.setFromMatrixPosition(camera.matrixWorld).applyMatrix4(this.inverse);
    for (const v of this.views) v.draw(this.right, this.up, this.eye);
  }
}

// The camera of the server room picture (1344 x 756), solved from its platform's rings: focal length in pixels, height and pitch with
// the platform's middle at the origin and the camera 1 away; `size` turns that into the model's units (the crab 290 px tall).
const ROOM = {
  width: 1344,
  height: 756,
  focal: 1149.67,
  eye: 0.22724,
  pitch: 0.005638,
  wall: 0.95,
  size: 3.1,
  zoom: 0.92,
  rise: 0.16,
};
const ROOM_VERT =
  "uniform mat4 projector; varying vec4 p; void main() { vec4 w = modelMatrix * vec4(position, 1.0); p = projector * w; gl_Position = projectionMatrix * viewMatrix * w; }";
const ROOM_FRAG =
  "uniform sampler2D map; varying vec4 p; void main() { gl_FragColor = vec4(texture2D(map, p.xy / p.w * 0.5 + 0.5).rgb, 1.0); }";

function placeRoomCamera(camera: THREE.PerspectiveCamera) {
  camera.position.set(0, ROOM.eye * ROOM.size, ROOM.size);
  camera.rotation.set(-ROOM.pitch, 0, 0);
}
/** The picture thrown from its own camera onto a floor and a round wall, so it has depth when the view moves. */
function createRoom(map: THREE.Texture) {
  const room = new THREE.Group();
  map.wrapS = map.wrapT = THREE.MirroredRepeatWrapping; // just past the picture's edges when the view moves
  map.needsUpdate = true;
  const from = new THREE.PerspectiveCamera(
    THREE.MathUtils.radToDeg(2 * Math.atan(ROOM.height / 2 / ROOM.focal)),
    ROOM.width / ROOM.height,
    0.1,
    50,
  );
  placeRoomCamera(from);
  from.updateMatrixWorld();
  const projector = new THREE.Matrix4().multiplyMatrices(
    from.projectionMatrix,
    from.matrixWorldInverse,
  );
  const material = new THREE.ShaderMaterial({
    vertexShader: ROOM_VERT,
    fragmentShader: ROOM_FRAG,
    uniforms: { map: { value: map }, projector: { value: projector } },
    side: THREE.DoubleSide,
    toneMapped: false,
  });
  const s = ROOM.size;
  const floor = new THREE.Mesh(
    new THREE.PlaneGeometry(6 * s, 1.85 * s).rotateX(-Math.PI / 2).translate(0, 0, -0.225 * s),
    material,
  );
  const wall = new THREE.Mesh(
    new THREE.CylinderGeometry(
      ROOM.wall * s,
      ROOM.wall * s,
      3 * s,
      96,
      1,
      true,
      Math.PI * 0.45,
      Math.PI * 1.1,
    ).translate(0, 1.5 * s, 0),
    material,
  );
  // the cast shadow, and a soft dark spot where the feet touch
  const shadow = new THREE.Mesh(
    new THREE.PlaneGeometry(4, 4).rotateX(-Math.PI / 2).translate(0, 0.002, 0),
    new THREE.ShadowMaterial({ opacity: 0.55, depthWrite: false }),
  );
  shadow.receiveShadow = true;
  const spot = new THREE.Mesh(
    new THREE.PlaneGeometry(0.62, 0.5).rotateX(-Math.PI / 2).translate(0, 0.003, 0),
    new THREE.ShaderMaterial({
      transparent: true,
      depthWrite: false,
      vertexShader:
        "varying vec2 a; void main() { a = uv * 2.0 - 1.0; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }",
      fragmentShader:
        "varying vec2 a; void main() { float d = 1.0 - smoothstep(0.1, 1.0, length(a)); gl_FragColor = vec4(0.0, 0.0, 0.0, 0.7 * d); }",
    }),
  );
  room.add(floor, wall, shadow, spot);
  return room;
}

export function createBattleCrab(container: HTMLElement, options: BattleCrabOptions): BattleCrab {
  const renderer = new THREE.WebGLRenderer({ alpha: true, antialias: true });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
  renderer.setClearColor(0, 0);
  const canvas = renderer.domElement;
  canvas.style.cssText = "display:block;width:100%;height:100%;";
  canvas.setAttribute("role", "img");
  canvas.setAttribute("aria-label", "Battle Crab with an enchanted sword and a shield");
  container.appendChild(canvas);

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(24, 1, 0.1, 20);
  const turn = new THREE.Group();
  const pivot = new THREE.Group(); // the view turns about the platform
  pivot.add(camera);
  scene.add(turn, pivot);
  const sun = new THREE.DirectionalLight(0xfff2e0, 1.9);
  sun.position.set(1.5, 2, 2.5);
  scene.add(sun);
  if (options.room) {
    // the room's light: cold from the racks behind, warm from the ring in the floor
    scene.add(new THREE.HemisphereLight(0xb4d4e4, 0x7a5236, 2.3));
    const cold = new THREE.DirectionalLight(0x6fd0f0, 2.6);
    cold.position.set(-2, 1.4, -1.8);
    const warm = new THREE.DirectionalLight(0xff9a4a, 1.6);
    warm.position.set(2, 0.3, -1.2);
    scene.add(cold, warm);
    sun.intensity = 2.7;
    sun.position.set(-0.9, 2.6, 1.5);
    sun.castShadow = true;
    sun.shadow.mapSize.set(1024, 1024);
    sun.shadow.radius = 5;
    sun.shadow.bias = -0.002;
    Object.assign(sun.shadow.camera, {
      left: -0.9,
      right: 0.9,
      top: 0.9,
      bottom: -0.9,
      near: 0.5,
      far: 6,
    });
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFShadowMap;
  } else scene.add(new THREE.HemisphereLight(0xffffff, 0x7a7068, 2.6));
  turn.rotation.y = -Math.PI / 2 + THREE.MathUtils.degToRad(options.angle ?? -30); // the model faces +X

  let mixer: THREE.AnimationMixer | undefined;
  let glow: SwordGlow | undefined;
  let frame = 0;
  let last = 0;
  let visible = true;
  let gone = false;
  /** How far the box has been scrolled away: 0 at the top of the page, 1 when it is out of sight. */
  const scrolled = () => {
    const y = Math.max(0, window.scrollY);
    return THREE.MathUtils.clamp(
      y / Math.max(1, container.getBoundingClientRect().bottom + y),
      0,
      1,
    );
  };
  const maps: THREE.Texture[] = [];

  const resize = () => {
    const w = container.clientWidth || 1;
    const h = container.clientHeight || 1;
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    if (options.room) {
      // a little more than the picture (mirrored past its edges, for a page that fades them out); narrow boxes cut its sides, and
      // the crab grows to stay readable
      const shown = Math.min(ROOM.height, ROOM.width / camera.aspect) / ROOM.zoom;
      camera.fov = THREE.MathUtils.radToDeg(2 * Math.atan(shown / 2 / ROOM.focal));
      placeRoomCamera(camera);
      camera.updateProjectionMatrix();
      turn.scale.setScalar(camera.aspect < 1.6 ? 1.45 : 1.15);
      if (!frame) draw();
      return;
    }
    // the whole model with its sword at any turn: 0.8 high, 1.05 wide
    const fit =
      Math.max(0.8, 1.05 / camera.aspect) / 2 / Math.tan(THREE.MathUtils.degToRad(camera.fov / 2));
    camera.position.set(0, 0.06, fit);
    camera.lookAt(0, -0.02, 0);
    camera.updateProjectionMatrix();
    if (!frame) draw();
  };
  const draw = () => {
    scene.updateMatrixWorld();
    camera.updateMatrixWorld();
    glow?.draw(camera);
    renderer.render(scene, camera);
  };
  const tick = (now: number) => {
    frame = requestAnimationFrame(tick);
    const dt = Math.min((now - last) / 1000, 0.05);
    last = now;
    mixer?.update(dt);
    glow?.step(dt);
    // the room moves with the page's scroll only, and only up and down: the view rises over the platform
    if (options.room)
      pivot.rotation.x += (-ROOM.rise * scrolled() - pivot.rotation.x) * (1 - Math.exp(-10 * dt));
    draw();
  };
  // stands still for visitors who ask for less motion, and while off screen
  const still = window.matchMedia("(prefers-reduced-motion: reduce)");
  const run = () => {
    const on = visible && !gone && !still.matches && !!mixer;
    if (on && !frame) {
      last = performance.now();
      frame = requestAnimationFrame(tick);
    }
    if (!on && frame) {
      cancelAnimationFrame(frame);
      frame = 0;
    }
  };
  const seen = new IntersectionObserver(([e]) => {
    visible = e?.isIntersecting ?? true;
    run();
  });
  const sized = new ResizeObserver(resize);
  seen.observe(container);
  sized.observe(container);
  still.addEventListener("change", run);

  if (options.drag ?? true) {
    canvas.style.cursor = "grab";
    canvas.style.touchAction = "pan-y";
    canvas.addEventListener("pointerdown", (e) => canvas.setPointerCapture(e.pointerId));
    canvas.addEventListener("pointermove", (e) => {
      if (!canvas.hasPointerCapture(e.pointerId)) return;
      turn.rotation.y += e.movementX * 0.01;
      if (!frame) draw();
    });
  }

  const textures = new THREE.TextureLoader();
  const load = async (url: string, flipY = false) => {
    const t = await textures.loadAsync(url);
    t.flipY = flipY;
    t.colorSpace = THREE.NoColorSpace;
    t.generateMipmaps = false;
    t.minFilter = THREE.LinearFilter;
    t.needsUpdate = true;
    maps.push(t);
    return t;
  };
  Promise.all([
    new GLTFLoader().loadAsync(options.url),
    load(GLOW.tex.flow),
    load(GLOW.tex.spark),
    load(GLOW.tex.star),
    load(GLOW.tex.ray),
    options.room ? load(options.room, true) : undefined,
  ])
    .then(([gltf, flow, spark, star, ray, room]) => {
      if (gone) return;
      gltf.scene.traverse((o) => {
        o.frustumCulled = false;
      });
      turn.add(gltf.scene);
      mixer = new THREE.AnimationMixer(gltf.scene);
      const idle = gltf.animations[0];
      if (idle) mixer.clipAction(idle).play();
      mixer.update(0);
      if (room) {
        gltf.scene.traverse((o) => {
          o.castShadow = true;
        });
        gltf.scene.updateMatrixWorld(true);
        const feet = new THREE.Box3().setFromObject(
          gltf.scene.getObjectByProperty("isSkinnedMesh", true) ?? gltf.scene,
          true,
        );
        gltf.scene.position.y -= feet.min.y / turn.scale.y; // onto the floor
        scene.add(createRoom(room));
      }
      const hand = gltf.scene.getObjectByName(THREE.PropertyBinding.sanitizeNodeName("Sword Bone"));
      if (hand && (options.glow ?? true)) {
        glow = new SwordGlow(options.glowScale ?? 1, { flow, spark, star, ray });
        hand.add(glow.object);
      }
      resize();
      run();
      options.onReady?.();
    })
    .catch((e: unknown) =>
      options.onError ? options.onError(e) : console.error("Battle Crab:", e),
    );

  return {
    dispose() {
      gone = true;
      run();
      seen.disconnect();
      sized.disconnect();
      still.removeEventListener("change", run);
      scene.traverse((o) => {
        if (!(o instanceof THREE.Mesh)) return;
        o.geometry.dispose();
        for (const m of [o.material].flat() as THREE.Material[]) {
          (m as THREE.MeshStandardMaterial).map?.dispose();
          m.dispose();
        }
      });
      for (const t of maps) t.dispose();
      renderer.dispose();
      canvas.remove();
    },
  };
}
