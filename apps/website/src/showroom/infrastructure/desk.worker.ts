// The desk in 3D. It has a thread of its own, so the page stays quick whatever happens here.
import * as T from 'three'
import { Show } from '../../lighting/application/show'
import { clock } from '../../lighting/application/store'
import type { Rgb } from '../../lighting/domain/colour'
import { DEVICES, type DeviceId } from '../../lighting/domain/devices'
import type { FromDesk, ToDesk, View } from '../application/messages'
import { distance, STATIONS, type Station, stationAt } from '../domain/camera'
import { Floor } from './floor'
import { buildCard, buildCase, buildKeyboard, buildMouse, buildSpeakers } from './furniture'
import { Picture } from './picture'

const say = (message: FromDesk) => self.postMessage(message)
const FOV = 26

/** When each device comes on at the start, in seconds. */
const COMES_ON: Record<DeviceId, number> = { mainboard: 0.15, gpu: 0.7, keyboard: 0.95, speakers: 1.35, mouse: 1.6 }

class Desk {
  private readonly renderer: T.WebGLRenderer
  private readonly scene = new T.Scene()
  private readonly camera = new T.PerspectiveCamera(FOV, 1, 0.5, 60)
  private readonly floor = new Floor()
  private readonly tower = buildCase(this.floor)
  private readonly lamps = {
    mainboard: this.tower,
    gpu: buildCard(),
    keyboard: buildKeyboard(this.floor),
    mouse: buildMouse(this.floor),
    speakers: buildSpeakers(this.floor),
  }
  private readonly show = new Show()
  private readonly picture: Picture
  private readonly target = new T.Vector3()
  private station: Station | null = null
  private pointer: [number, number] = [0, 0]
  /** How bright each device is because another one is looked at. */
  private readonly dim = Object.fromEntries(DEVICES.map((d) => [d.id, 1])) as Record<DeviceId, number>
  private spin = 0
  private last = 0
  private began = 0
  private asked = false
  private told = false
  /** 2 is everything, 0 is without a mirror and with few pixels. */
  private tier: number
  /** The most device pixels per CSS pixel, for each tier. */
  private readonly sharpness: readonly number[]
  /** The processor calculates the pictures: only a few, so that something is left for the page. */
  private readonly slow: boolean
  private frames: number[] = []

  constructor(
    canvas: OffscreenCanvas,
    private view: View,
    private readonly always: boolean,
    small: boolean,
  ) {
    const context = (failIfMajorPerformanceCaveat: boolean) =>
      canvas.getContext('webgl2', {
        alpha: true,
        premultipliedAlpha: true,
        antialias: false,
        depth: false,
        powerPreference: 'low-power',
        failIfMajorPerformanceCaveat,
      })
    const gl = context(!always)
    if (!gl) throw new Error('no WebGL')
    // no graphics card: only when it was asked for, and then with few pixels
    const slow = isSoftware(gl)
    this.slow = slow
    if (slow && !always) throw new Error('no graphics card')
    this.sharpness = slow ? [0.4, 0.4, 0.4] : [1, 1.35, 2]
    this.tier = slow ? 0 : small ? 1 : 2
    this.renderer = new T.WebGLRenderer({ canvas, context: gl })
    this.renderer.autoClear = false
    this.renderer.toneMapping = T.NoToneMapping
    this.renderer.outputColorSpace = T.LinearSRGBColorSpace
    this.picture = new Picture(this.renderer, slow ? 0 : 4)
    this.scene.environment = surroundings(this.renderer)
    this.scene.environmentIntensity = 1.1
    this.scene.add(this.floor.mesh, ...Object.values(this.lamps).map((l) => l.group))
    // what was drawn once, like the surroundings, would be lost with the context: the picture takes over
    canvas.addEventListener('webglcontextlost', () => {
      this.view = { ...this.view, hidden: true }
      say('unable')
    })
    this.resize()
    this.ask()
  }

  update(change: Partial<View>) {
    const before = this.view
    this.view = { ...before, ...change }
    if (this.view.width !== before.width || this.view.height !== before.height || this.view.density !== before.density)
      this.resize()
    // the time without pictures is not the time one took
    if ((before.hidden && !this.view.hidden) || before.still !== this.view.still) this.last = 0
    this.ask()
  }

  private resize() {
    const { width, height, density } = this.view
    const ratio = Math.min(density, this.sharpness[this.tier] ?? 1)
    this.renderer.setPixelRatio(ratio)
    this.renderer.setSize(width, height, false)
    this.picture.resize(Math.round(width * ratio), Math.round(height * ratio))
    this.floor.resize(width * ratio, height * ratio, this.tier > 0)
    this.camera.aspect = width / height
  }

  /** One picture at the next refresh of the screen; while something moves it asks for the next one itself. */
  private ask() {
    if (this.asked || this.view.hidden) return
    this.asked = true
    const next = this.slow
      ? (then: (time: number) => void) => setTimeout(() => then(performance.now()), 150)
      : requestAnimationFrame
    next((time) => {
      this.asked = false
      if (this.view.hidden) return
      this.draw(time / 1000)
      if (!this.told) {
        this.told = true
        say('shown')
      }
      if (!this.view.still) this.ask()
    })
  }

  private draw(time: number) {
    const { still, light, close, place } = this.view
    const passed = this.last ? Math.min(0.1, time - this.last) : 0
    // standing still, pictures are drawn only for changes: the gaps between them say nothing about speed
    if (this.last && !still) this.watch(time - this.last)
    this.last = time
    this.began ||= time
    const age = still ? 99 : time - this.began

    const picture = this.show.picture(light, clock(), !still)
    // the others are dimmed only where the camera is close: at the list of devices
    const near = Math.max(0, 1 - Math.abs((still ? Math.round(place) : place) - STATIONS.indexOf('devices')))
    for (const { id } of DEVICES) {
      const wanted = close && close !== id ? 1 - 0.88 * near : 1
      this.dim[id] += (wanted - this.dim[id]) * (still ? 1 : 1 - Math.exp(-passed * 7))
      const on = ease((age - COMES_ON[id]) / 1.1)
      this.lamps[id].show(dimmed(picture[id], this.dim[id] * on))
    }
    this.spin += passed * 5 * ease(age / 2.5)
    this.tower.spin(this.spin)

    this.move(passed)
    if (this.tier > 0) this.floor.reflect(this.renderer, this.scene, this.camera, this.target)
    this.picture.draw(this.scene, this.camera)
  }

  /** The camera follows the page and, a little, the pointer. */
  private move(passed: number) {
    const { width, height, place, close, still } = this.view
    const wanted = stationAt(still ? Math.round(place) : place, height > width, close)
    const k = still || !this.station ? 1 : 1 - Math.exp(-passed * 5)
    const s = this.station ? between(this.station, wanted, k) : wanted
    this.station = s
    const [px, py] = still ? [0, 0] : this.view.pointer
    this.pointer = [
      this.pointer[0] + (px - this.pointer[0]) * k * 0.6,
      this.pointer[1] + (py - this.pointer[1]) * k * 0.6,
    ]
    const round = s.round + this.pointer[0] * 0.09
    const up = Math.max(0.03, s.up + this.pointer[1] * 0.035)
    const far = distance(s, FOV, width / height)
    this.target.set(...s.target)
    this.camera.position.set(
      s.target[0] + far * Math.sin(round) * Math.cos(up),
      s.target[1] + far * Math.sin(up),
      s.target[2] + far * Math.cos(round) * Math.cos(up),
    )
    this.camera.lookAt(this.target)
    this.camera.setViewOffset(width, height, (0.5 - s.frame[0]) * width, (0.5 - s.frame[1]) * height, width, height)
    this.camera.updateMatrixWorld()
  }

  /** Does less when the device is too slow for this, and gives up when that is not enough. */
  private watch(took: number) {
    if (this.always || took > 0.5) return
    this.frames.push(took)
    if (this.frames.length < 50) return
    const middle = this.frames.slice(10).sort((a, b) => a - b)[20] ?? 0
    this.frames = []
    if (middle < 0.026) return
    if (this.tier > 0) {
      this.tier--
      this.resize()
    } else if (middle > 0.05) {
      this.view = { ...this.view, hidden: true }
      say('unable')
    }
  }
}

/** Whether the processor does the work of a graphics card; browsers do not always say so by themselves. */
function isSoftware(gl: WebGL2RenderingContext) {
  const info = gl.getExtension('WEBGL_debug_renderer_info')
  const name = String(gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER))
  return /swiftshader|llvmpipe|softpipe|software|basic render/i.test(name)
}

const ease = (k: number) => {
  const c = Math.min(1, Math.max(0, k))
  return c * c * (3 - 2 * c)
}
const dimmed = (leds: readonly Rgb[], by: number): readonly Rgb[] =>
  by > 0.995 ? leds : leds.map(([r, g, b]) => [r * by, g * by, b * by] as const)

function between(a: Station, b: Station, k: number): Station {
  const mix = <V extends readonly number[]>(x: V, y: V) => x.map((v, i) => v + ((y[i] ?? v) - v) * k) as unknown as V
  return {
    target: mix(a.target, b.target),
    round: a.round + (b.round - a.round) * k,
    up: a.up + (b.up - a.up) * k,
    fits: mix(a.fits, b.fits),
    frame: mix(a.frame, b.frame),
  }
}

/** A dark room with two soft lamps, for the edges and the glass. */
function surroundings(renderer: T.WebGLRenderer) {
  const room = new T.Scene()
  const lamp = (x: number, y: number, z: number, w: number, h: number, light: number) => {
    const mesh = new T.Mesh(
      new T.PlaneGeometry(w, h),
      new T.MeshBasicMaterial({ color: new T.Color(light, light, light), side: T.DoubleSide }),
    )
    mesh.position.set(x, y, z)
    mesh.lookAt(0, 0, 0)
    room.add(mesh)
  }
  lamp(-6, 7, 4, 7, 2, 5)
  lamp(8, 3, 3, 1.2, 7, 3)
  lamp(0, 6, -8, 12, 1, 2.5)
  const maker = new T.PMREMGenerator(renderer)
  const { texture } = maker.fromScene(room, 0.03)
  maker.dispose()
  return texture
}

let desk: Desk | null = null
self.onmessage = ({ data }: MessageEvent<ToDesk>) => {
  if (!('canvas' in data)) return desk?.update(data.view)
  try {
    desk = new Desk(data.canvas, data.view as View, data.always, data.small)
  } catch {
    say('unable')
  }
}
