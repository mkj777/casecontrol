// Builds what stands on the desk. All of it is made of simple shapes here, there are no model files.
import * as T from 'three'
import { RoundedBoxGeometry } from 'three/examples/jsm/geometries/RoundedBoxGeometry.js'
import type { Rgb } from '../../lighting/domain/colour'
import { FAN_LEDS, FANS, STRIP_LEDS } from '../../lighting/domain/devices'
import { CASE, FAN_PLACES, FAN_RADIUS, KEYBOARD, KEYS, MOUSE, SPEAKERS, STRIP_PATH } from '../domain/desk'
import type { Floor } from './floor'
import { adds, bladeMaterial, halo, LedRows, ledMaterial } from './leds'

const glsl = String.raw

const matt = (shade: number, roughness = 0.55, metalness = 0.3) =>
  new T.MeshStandardMaterial({ color: new T.Color(shade, shade, shade), roughness, metalness })

const METAL = matt(0.012, 0.42, 0.75)
const BOARD = matt(0.014, 0.7, 0.2)
const PLASTIC = matt(0.018, 0.5, 0.1)
const EDGE = matt(0.05, 0.35, 0.9)

function box(w: number, h: number, d: number, material: T.Material, x = 0, y = 0, z = 0, radius = 0.03) {
  const r = Math.min(radius, w / 2.01, h / 2.01, d / 2.01)
  const mesh = new T.Mesh(new RoundedBoxGeometry(w, h, d, 3, r), material)
  mesh.position.set(x, y, z)
  return mesh
}

const linear = (c: Rgb, to: T.Color, power = 1) =>
  to.setRGB(c[0] / 255, c[1] / 255, c[2] / 255, T.SRGBColorSpace).multiplyScalar(power)

/** Something on the desk that takes the colours of its LEDs. */
export interface Lamp {
  readonly group: T.Group
  show(leds: readonly Rgb[]): void
}

function mean(leds: readonly Rgb[], from: number, count: number, to: T.Color, power: number) {
  const one = new T.Color()
  to.setRGB(0, 0, 0)
  for (let i = from; i < from + count; i++) {
    const c = leds[i]
    if (c) to.add(linear(c, one))
  }
  return to.multiplyScalar(power / Math.max(1, count))
}

export function buildCase(floor: Floor): Lamp & { spin(angle: number): void } {
  const group = new T.Group()
  group.position.set(...CASE.at)
  const { width: w, height: h, depth: d, foot } = CASE
  const mid = foot + h / 2
  // frame: floor, roof, back wall and four posts, so that two sides are glass
  group.add(
    box(w, 0.12, d, METAL, 0, foot + 0.06, 0, 0.05),
    box(w, 0.1, d, METAL, 0, foot + h - 0.05, 0, 0.05),
    box(w, h, 0.08, METAL, 0, mid, -d / 2 + 0.04),
    box(0.1, h, d, METAL, -w / 2 + 0.05, mid, 0, 0.04),
  )
  for (const x of [-w / 2 + 0.05, w / 2 - 0.05])
    for (const z of [-d / 2 + 0.05, d / 2 - 0.05]) group.add(box(0.1, h, 0.1, EDGE, x, mid, z, 0.04))
  for (const x of [-w / 2 + 0.35, w / 2 - 0.35])
    for (const z of [-d / 2 + 0.3, d / 2 - 0.3]) group.add(box(0.4, foot, 0.3, PLASTIC, x, foot / 2, z))

  // mainboard with cooler, memory (without light: CaseControl does not drive it) and graphics card
  group.add(box(2.45, 3.1, 0.06, BOARD, -0.72, 2.85, -1.05))
  const traces = matt(0.03, 0.6, 0.5)
  for (let i = 0; i < 4; i++) group.add(box(0.07, 1.25, 0.24, i % 2 ? EDGE : METAL, 0.02 + i * 0.12, 3.45, -0.92, 0.02))
  group.add(box(0.42, 1.3, 0.3, traces, -1.6, 3.5, -0.9, 0.06), box(1.2, 0.3, 0.26, traces, -0.85, 4.25, -0.92, 0.06))
  for (let i = 0; i < 5; i++) group.add(box(0.36, 0.035, 0.34, METAL, -1.6, 3.05 + i * 0.22, -0.88, 0.01))
  group.add(box(1.5, 0.16, 0.14, traces, -0.8, 1.62, -0.98))
  const pump = new T.Mesh(new T.CylinderGeometry(0.4, 0.43, 0.42, 48).rotateX(Math.PI / 2), METAL)
  pump.position.set(-0.82, 3.42, -0.78)
  const rim = new T.Mesh(new T.TorusGeometry(0.39, 0.018, 12, 64), EDGE)
  rim.position.set(-0.82, 3.42, -0.57)
  group.add(pump, rim)
  const rubber = matt(0.01, 0.75, 0)
  for (const [i, x] of [-0.98, -0.72].entries()) {
    const path = new T.CatmullRomCurve3([
      new T.Vector3(x, 3.6, -0.6),
      new T.Vector3(x + 0.15, 4.0, -0.18 - i * 0.12),
      new T.Vector3(x + 0.8, 4.35, -0.2 - i * 0.1),
      new T.Vector3(x + 1.5, 4.8, -0.5),
    ])
    group.add(new T.Mesh(new T.TubeGeometry(path, 40, 0.065, 12), rubber))
  }
  group.add(box(2.4, 0.16, 1.1, METAL, -0.5, 4.62, -0.35, 0.03))

  const rings = new LedRows(FAN_LEDS, FANS, true)
  const blade = bladeShape()
  const blades: T.ShaderMaterial[] = []
  const lights: T.PointLight[] = []
  const pools: T.Color[] = []
  FAN_PLACES.forEach(({ at, turn }, i) => {
    const fan = new T.Group()
    fan.position.set(...at)
    fan.rotation.set(...turn)
    const R = FAN_RADIUS
    const ring = new T.TorusGeometry(R - 0.03, 0.034, 12, 96)
    // along the ring, not around the tube
    fan.add(new T.Mesh(ring, ledMaterial(rings, i, 1.9)))
    const inner = new T.Mesh(new T.TorusGeometry(0.2, 0.012, 8, 48), ledMaterial(rings, i, 0.8))
    inner.position.z = 0.13
    const material = bladeMaterial(rings, i, R)
    blades.push(material)
    const hub = new T.Mesh(new T.CylinderGeometry(0.19, 0.2, 0.2, 32).rotateX(Math.PI / 2), METAL)
    hub.position.z = 0.02
    fan.add(new T.Mesh(blade, material), inner, hub, frame(R))
    group.add(fan)
    if (i === 1 || i === 3 || i === 5) {
      const light = new T.PointLight(0xffffff, 0, 7, 1.6)
      light.position.set(at[0] * 0.75, at[1] + (i === 3 ? 0.7 : 0), at[2] + 0.75)
      group.add(light)
      lights.push(light)
    }
    pools.push(floor.pool(i, at[0], at[1], at[2] + CASE.at[2] + (i < 3 ? 0.9 : 0.6), i < 3 ? 1.5 : 1))
  })

  const strip = new LedRows(STRIP_LEDS, 1, false)
  const path = new T.CurvePath<T.Vector3>()
  STRIP_PATH.forEach((p, i) => {
    const next = STRIP_PATH[i + 1]
    if (next) path.add(new T.LineCurve3(new T.Vector3(...p), new T.Vector3(...next)))
  })
  group.add(new T.Mesh(new T.TubeGeometry(path, 180, 0.03, 8), ledMaterial(strip, 0, 1.7)))
  const back = new T.PointLight(0xffffff, 0, 6, 1.5)
  back.position.set(0.1, 4.1, 0.9)
  group.add(back)

  // glass is only seen by what it mirrors: two pale streaks of light
  const glass = new T.ShaderMaterial({
    ...adds,
    vertexShader: glsl`
      varying vec2 v; varying vec3 e;
      void main() { v = uv; vec4 p = modelViewMatrix * vec4(position, 1.); e = normalize(p.xyz); gl_Position = projectionMatrix * p; }`,
    fragmentShader: glsl`
      varying vec2 v; varying vec3 e;
      void main() {
        float s = v.x * .8 + v.y * .55 + e.x * 1.6;
        float a = smoothstep(.62, .66, s) * smoothstep(.95, .7, s) + .5 * smoothstep(1.02, 1.04, s) * smoothstep(1.13, 1.06, s);
        gl_FragColor = vec4(vec3(.012, .0125, .014) * a * (.35 + .65 * v.y) + .0012, 0.);
      }`,
  })
  const pane = box(w - 0.06, h - 0.1, 0.03, glass, 0, mid, d / 2 - 0.02, 0.01)
  const side = box(0.03, h - 0.1, d - 0.12, glass, w / 2 - 0.02, mid, 0, 0.01)
  pane.renderOrder = side.renderOrder = 5
  group.add(pane, side)

  const of = [1, 3, 5]
  return {
    group,
    show(leds) {
      rings.set(leds.slice(0, FANS * FAN_LEDS))
      strip.set(leds.slice(FANS * FAN_LEDS))
      lights.forEach((l, i) => {
        l.intensity = 13
        mean(leds, (of[i] ?? 0) * FAN_LEDS, FAN_LEDS, l.color, 1)
      })
      back.intensity = 14
      mean(leds, FANS * FAN_LEDS + 9, 18, back.color, 1)
      pools.forEach((p, i) => void mean(leds, i * FAN_LEDS, FAN_LEDS, p, 1))
    },
    spin(angle) {
      blades.forEach((m, i) => {
        if (m.uniforms.spin) m.uniforms.spin.value = angle * (i % 2 ? -1 : 1) + i
      })
    },
  }
}

/** Nine bent blades around the hub. */
function bladeShape() {
  const at: number[] = []
  const index: number[] = []
  const [turns, steps] = [9, 10]
  for (let b = 0; b < turns; b++)
    for (let i = 0; i <= steps; i++) {
      const k = i / steps
      const r = 0.17 + k * (FAN_RADIUS - 0.26)
      const a = (b / turns) * Math.PI * 2 + k * 0.75
      const half = 0.2 + 0.08 * k
      for (const s of [-1, 1])
        at.push(r * Math.cos(a + s * half), r * Math.sin(a + s * half), s * 0.07 * (1.1 - 0.5 * k))
      const p = at.length / 3
      if (i) index.push(p - 4, p - 3, p - 2, p - 3, p - 1, p - 2)
    }
  const shape = new T.BufferGeometry()
  shape.setAttribute('position', new T.Float32BufferAttribute(at, 3))
  shape.setIndex(index)
  return shape
}

/** The square frame of a fan with its round opening. */
function frame(radius: number) {
  const s = radius + 0.025
  const c = 0.1
  const outer = new T.Shape()
  outer
    .moveTo(-s + c, -s)
    .lineTo(s - c, -s)
    .quadraticCurveTo(s, -s, s, -s + c)
    .lineTo(s, s - c)
  outer
    .quadraticCurveTo(s, s, s - c, s)
    .lineTo(-s + c, s)
    .quadraticCurveTo(-s, s, -s, s - c)
  outer.lineTo(-s, -s + c).quadraticCurveTo(-s, -s, -s + c, -s)
  outer.holes.push(new T.Path().absarc(0, 0, radius - 0.02, 0, Math.PI * 2, true))
  const g = new T.ExtrudeGeometry(outer, { depth: 0.2, bevelEnabled: false, curveSegments: 48 })
  const mesh = new T.Mesh(g, PLASTIC)
  mesh.position.z = -0.17
  return mesh
}

export function buildCard(): Lamp {
  const group = new T.Group()
  group.position.set(-0.55, 1.98, -0.28 + CASE.at[2])
  group.add(box(2.75, 0.46, 1.25, METAL, 0, 0, 0, 0.08), box(2.79, 0.06, 1.29, EDGE, 0, 0.2, 0, 0.03))
  // slats of the cooler on the side that faces the glass
  for (let i = 0; i < 26; i++) group.add(box(0.02, 0.2, 0.04, EDGE, -1.25 + i * 0.1, -0.1, 0.625, 0.008))
  const bars = [
    { w: 1.25, x: -0.62 },
    { w: 1.0, x: 0.72 },
  ].map(({ w, x }) => {
    const material = new T.MeshBasicMaterial({ color: 0 })
    const bar = box(w, 0.035, 0.03, material, x, 0.1, 0.64, 0.012)
    group.add(bar)
    return material.color
  })
  const light = new T.PointLight(0xffffff, 0, 3.5, 1.6)
  light.position.set(0, 0.35, 1)
  group.add(light)
  return {
    group,
    show(leds) {
      bars.forEach((c, i) => void linear(leds[i] ?? [0, 0, 0], c, 1.25))
      light.intensity = 3.5
      mean(leds, 0, 2, light.color, 1)
    },
  }
}

/** The legends of the keys, drawn once, one cell each. */
function legends() {
  const cell = 64
  const canvas = new OffscreenCanvas(cell * 8, cell * 8)
  const c = canvas.getContext('2d')
  if (c) {
    c.fillStyle = '#fff'
    c.textAlign = 'center'
    c.textBaseline = 'middle'
    KEYS.forEach(({ legend }, i) => {
      c.font = `600 ${legend.length > 1 ? 21 : 34}px "Segoe UI", system-ui, sans-serif`
      c.fillText(legend, (i % 8) * cell + cell / 2, Math.floor(i / 8) * cell + cell / 2 + 2)
    })
  }
  const texture = new T.CanvasTexture(canvas)
  texture.flipY = false
  texture.anisotropy = 4
  return texture
}

export function buildKeyboard(floor: Floor): Lamp {
  const { pitch, at, tilt } = KEYBOARD
  const group = new T.Group()
  group.position.set(at[0], 0.17, at[2])
  group.rotation.x = tilt
  group.add(box(15 * pitch + 0.16, 0.2, 5 * pitch + 0.16, METAL, 0, -0.02, 0, 0.07))
  const n = KEYS.length
  const caps = new T.InstancedMesh(new RoundedBoxGeometry(1, 0.13, 1, 3, 0.05), matt(0.022, 0.6, 0), n)
  const glow = new T.InstancedMesh(
    new T.PlaneGeometry(1, 1).rotateX(-Math.PI / 2),
    new T.MeshBasicMaterial({ color: 0xffffff }),
    n,
  )
  const letters = new T.InstancedMesh(
    new T.PlaneGeometry(1, 1).rotateX(-Math.PI / 2),
    new T.ShaderMaterial({
      ...adds,
      uniforms: { atlas: { value: legends() } },
      vertexShader: glsl`
        attribute vec2 cell; varying vec2 v; varying vec3 c;
        void main() {
          v = (cell + vec2(uv.x, 1. - uv.y)) / 8.; c = instanceColor;
          gl_Position = projectionMatrix * modelViewMatrix * instanceMatrix * vec4(position, 1.);
        }`,
      fragmentShader: glsl`
        uniform sampler2D atlas; varying vec2 v; varying vec3 c;
        void main() { gl_FragColor = vec4(c * texture2D(atlas, v).a * 1.5, 0.); }`,
    }),
    n,
  )
  const m = new T.Matrix4()
  const cells = new Float32Array(n * 2)
  KEYS.forEach(({ x, y, width }, i) => {
    const [px, pz] = [x * pitch, y * pitch]
    m.makeScale(width * pitch - 0.035, 1, pitch - 0.035).setPosition(px, 0.17, pz)
    caps.setMatrixAt(i, m)
    m.makeScale(width * pitch - 0.004, 1, pitch - 0.004).setPosition(px, 0.09, pz)
    glow.setMatrixAt(i, m)
    m.makeScale(pitch * 0.92, 1, pitch * 0.92).setPosition(px, 0.238, pz)
    letters.setMatrixAt(i, m)
    cells.set([i % 8, Math.floor(i / 8)], i * 2)
  })
  letters.geometry.setAttribute('cell', new T.InstancedBufferAttribute(cells, 2))
  group.add(caps, glow, letters)
  const lights = [-1, 1].map((s) => {
    const light = new T.PointLight(0xffffff, 0, 4, 1.8)
    light.position.set(s * 0.9, 0.75, 0)
    group.add(light)
    return light
  })
  const pools = [-1.3, 0, 1.3].map((x, i) => floor.pool(7 + i, at[0] + x, 0.4, at[2], 0.55))
  const c = new T.Color()
  for (let i = 0; i < n; i++) for (const mesh of [glow, letters]) mesh.setColorAt(i, c)
  // the left and the right half of the keys
  const halves = [KEYS.map((k) => k.x < 0), KEYS.map((k) => k.x >= 0)]
  return {
    group,
    show(leds) {
      for (let i = 0; i < n; i++) {
        linear(leds[i] ?? [0, 0, 0], c)
        letters.setColorAt(i, c)
        glow.setColorAt(i, c.multiplyScalar(1.15))
      }
      for (const mesh of [glow, letters]) if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true
      lights.forEach((l, i) => {
        const half = leds.filter((_, k) => halves[i]?.[k])
        l.intensity = 1.6
        mean(half, 0, half.length, l.color, 1)
      })
      pools.forEach((p, i) => {
        const third = leds.filter((_, k) => Math.floor(((KEYS[k]?.x ?? 0) + 7.5) / 5.01) === i)
        mean(third, 0, third.length, p, 1)
      })
    },
  }
}

export function buildMouse(floor: Floor): Lamp {
  const group = new T.Group()
  group.position.set(...MOUSE)
  group.rotation.y = -0.12
  const body = new T.SphereGeometry(1, 48, 32)
  const p = body.getAttribute('position')
  for (let i = 0; i < p.count; i++) {
    const [x, y, z] = [p.getX(i), p.getY(i), p.getZ(i)]
    // flat below, highest behind the middle, a little narrower at the grip
    const top = y > 0 ? y ** 0.8 * (0.36 + 0.1 * z) : y * 0.04
    p.setXYZ(i, x * (0.33 - 0.045 * Math.cos(z * 2.6)) * 1.1, 0.05 + top, z * 0.62)
  }
  body.computeVertexNormals()
  group.add(new T.Mesh(body, matt(0.02, 0.38, 0.1)))
  group.add(box(0.075, 0.14, 0.2, EDGE, 0, 0.36, -0.32, 0.035), box(0.012, 0.02, 0.34, BOARD, 0, 0.345, -0.42, 0.004))
  const material = new T.MeshBasicMaterial({ color: 0 })
  const logo = new T.Mesh(new T.TorusGeometry(0.062, 0.02, 10, 40).rotateX(-Math.PI / 2 + 0.28), material)
  logo.position.set(0, 0.458, 0.26)
  const shine = halo(0.9)
  shine.mesh.position.set(0, 0.5, 0.26)
  group.add(logo, shine.mesh)
  const pool = floor.pool(10, MOUSE[0], 0.55, MOUSE[2], 0.35)
  return {
    group,
    show(leds) {
      const c = leds[0] ?? [0, 0, 0]
      linear(c, material.color, 1.4)
      linear(c, shine.colour, 0.5)
      linear(c, pool)
    },
  }
}

export function buildSpeakers(floor: Floor): Lamp {
  const group = new T.Group()
  const parts = SPEAKERS.map(([x, , z], i) => {
    const one = new T.Group()
    one.position.set(x, 0, z)
    one.rotation.y = i ? -0.32 : 0.32
    const body = new T.Mesh(new RoundedBoxGeometry(1.24, 2.0, 1.05, 10, 0.36), PLASTIC)
    body.position.set(0, 1.08, 0)
    body.rotation.x = -0.05
    const foot = new T.Mesh(new T.CylinderGeometry(0.42, 0.5, 0.1, 48), METAL)
    foot.position.y = 0.05
    const cone = (r: number, y: number, forward: number) => {
      const g = new T.Group()
      const dish = new T.Mesh(
        new T.SphereGeometry(r, 40, 20, 0, Math.PI * 2, 0, 0.9).rotateX(-Math.PI / 2),
        matt(0.008, 0.8, 0),
      )
      dish.position.z = r * 0.55
      const surround = new T.Mesh(new T.TorusGeometry(r * 0.92, r * 0.1, 14, 56), EDGE)
      const cap = new T.Mesh(new T.SphereGeometry(r * 0.3, 24, 16), METAL)
      cap.scale.z = 0.5
      g.add(dish, surround, cap)
      g.position.set(0, y, forward)
      return g
    }
    // front light: a ring around the large cone
    const front = new T.MeshBasicMaterial({ color: 0 })
    const ring = new T.Mesh(new T.TorusGeometry(0.44, 0.022, 12, 80), front)
    ring.position.set(0, 0.92, 0.545)
    const rear = halo(3.4)
    rear.mesh.position.set(0, 1.1, -0.75)
    const shine = halo(1.7)
    shine.mesh.position.set(0, 0.92, 0.6)
    const light = new T.PointLight(0xffffff, 0, 4, 1.7)
    light.position.set(0, 1, 1.25)
    one.add(body, foot, cone(0.36, 0.92, 0.53), cone(0.15, 1.56, 0.5), ring, rear.mesh, shine.mesh, light)
    group.add(one)
    return {
      front,
      rear: rear.colour,
      shine: shine.colour,
      light,
      pools: [floor.pool(11 + i, x, 0.9, z + 0.9, 0.7), floor.pool(13 + i, x, 0.9, z - 0.9, 1.1)],
    }
  })
  return {
    group,
    show(leds) {
      parts.forEach((s, i) => {
        const [front, rear] = [leds[i] ?? [0, 0, 0], leds[2 + i] ?? [0, 0, 0]] as [Rgb, Rgb]
        linear(front, s.front.color, 1.35)
        linear(front, s.shine, 0.35)
        linear(rear, s.rear, 0.62)
        s.light.intensity = 3
        linear(front, s.light.color)
        if (s.pools[0]) linear(front, s.pools[0])
        if (s.pools[1]) linear(rear, s.pools[1])
      })
    },
  }
}
