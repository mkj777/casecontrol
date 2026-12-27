// The effects of the app, calculated as in crates/cc-core/src/effect.rs. tests/unit/effect.test.ts compares both.
import { fromLinear, type Rgb, same, toLinear, WHITE } from './colour'

export const EFFECTS = [
  { kind: 'breathing', name: 'Breathing', says: 'All of it gets darker and brighter.' },
  { kind: 'heartbeat', name: 'Heartbeat', says: 'Two beats and a rest.' },
  { kind: 'cycle', name: 'Colour cycle', says: 'All of it goes through the colours.' },
  { kind: 'wave', name: 'Wave', says: 'The colours move along.' },
  { kind: 'drift', name: 'Colour drift', says: 'Uneven bands that never repeat.' },
  { kind: 'aurora', name: 'Aurora', says: 'Soft patches that come and go.' },
  { kind: 'ocean', name: 'Ocean', says: 'Swell with foam on its peaks.' },
  { kind: 'twinkle', name: 'Twinkle', says: 'Single LEDs light up and fade.' },
  { kind: 'comet', name: 'Comet', says: 'A head with a tail.' },
  { kind: 'scanner', name: 'Scanner', says: 'A light that goes to and fro.' },
  { kind: 'ripple', name: 'Ripple', says: 'Rings that spread from random places.' },
  { kind: 'fire', name: 'Fire', says: 'A warm flicker.' },
] as const

export type EffectKind = (typeof EFFECTS)[number]['kind']

const rgb = (v: number): Rgb => [v >> 16, (v >> 8) & 255, v & 255]

export const PALETTES: readonly { name: string; colours: readonly Rgb[] }[] = [
  { name: 'Rainbow', colours: [0xff0000, 0xffc800, 0x00ff00, 0x00dcff, 0x0000ff, 0xff00c8].map(rgb) },
  { name: 'Sunset', colours: [0x4b0fa0, 0xd01a78, 0xff4d2e, 0xffa21f].map(rgb) },
  { name: 'Synthwave', colours: [0xff006e, 0x8338ec, 0x3a86ff, 0x00f5d4].map(rgb) },
  { name: 'Aurora', colours: [0x00c853, 0x00f5a0, 0x1e9bff, 0x7b2cff].map(rgb) },
  { name: 'Ocean', colours: [0x0010a0, 0x1040ff, 0x0096ff, 0x19dcb4].map(rgb) },
  { name: 'Ice', colours: [0x1428c8, 0x3c8cff, 0xa0e6ff].map(rgb) },
  { name: 'Forest', colours: [0x006428, 0x28b428, 0xa0dc28, 0xdca01e].map(rgb) },
  { name: 'Embers', colours: [0xa00000, 0xff2800, 0xff7800, 0xffb428].map(rgb) },
  { name: 'Candy', colours: [0xff2d78, 0xff82c8, 0x78c8ff, 0xb478ff].map(rgb) },
  { name: 'Warm white', colours: [0xff7a18, 0xff9b3d, 0xffc074].map(rgb) },
]

export const palette = (name: string): readonly Rgb[] => PALETTES.find((p) => p.name === name)?.colours ?? [WHITE]

export interface Effect {
  readonly kind: EffectKind
  /** Up to six. */
  readonly colours: readonly Rgb[]
  /** 0 (slow) to 100 (fast); every step is the same factor. */
  readonly speed: number
  /** 0 to 100: width, depth, tail, density or flicker. */
  readonly size: number
}

const OWN_COLOURS: Partial<Record<EffectKind, string>> = {
  cycle: 'Rainbow',
  wave: 'Rainbow',
  drift: 'Synthwave',
  aurora: 'Aurora',
  ocean: 'Ocean',
  fire: 'Embers',
}
const START: Partial<Record<EffectKind, { speed?: number; size?: number }>> = {
  breathing: { size: 95 },
  heartbeat: { speed: 70, size: 95 },
  twinkle: { size: 60 },
}

/** The effect as it starts: in the colours `shown` where it lives from the user's colours, else in its own. */
export function startEffect(kind: EffectKind, shown: readonly Rgb[]): Effect {
  const own = OWN_COLOURS[kind]
  const given = shown.filter((c, i) => c.some(Boolean) && shown.findIndex((o) => same(o, c)) === i).slice(0, 6)
  const colours = own ? palette(own) : given.length ? given : [WHITE]
  return { kind, colours, speed: 50, size: 50, ...START[kind] }
}

/** Whether the place of an LED counts, so that the effect can run over several devices as one. */
const hasPlace = (kind: EffectKind) => !['breathing', 'heartbeat', 'cycle', 'twinkle'].includes(kind)

export type Zone =
  | { readonly kind: 'single' | 'linear'; readonly leds: number }
  /** A grid of keys, row by row; `null` is a gap. */
  | { readonly kind: 'matrix'; readonly leds: number; readonly width: number; readonly map: readonly (number | null)[] }

/** Where a device's LEDs are on the way of an effect. */
export interface Places {
  readonly spots: readonly { readonly at: number; readonly seed: number }[]
  /** How far two LEDs are apart: nothing that moves is narrower, else it would vanish between them. */
  readonly gap: number
}

/** How much room the zones take on the way: a place per LED, for a grid one per column. */
export const room = (zones: readonly Zone[]) => zones.reduce((n, z) => n + (z.kind === 'matrix' ? z.width : z.leds), 0)

/** The places of the LEDs of `zones` when they fill the part `[start, length]` of the way. */
export function places(id: string, zones: readonly Zone[], [start, length]: readonly [number, number]): Places {
  const at: number[] = []
  let place = 0
  for (const zone of zones) {
    if (zone.kind === 'matrix') {
      const first = at.length
      zone.map.forEach((led, cell) => {
        if (led !== null) at[first + led] = place + (cell % zone.width)
      })
      place += zone.width
    } else for (let i = 0; i < zone.leds; i++) at.push(place++)
  }
  const gap = length / Math.max(1, place)
  let device = 0
  for (const c of id) device = (Math.imul(device, 31) + c.charCodeAt(0)) >>> 0
  return { gap, spots: at.map((p, i) => ({ at: start + (p + 0.5) * gap, seed: (device + i) >>> 0 })) }
}

type Light = readonly [number, number, number]
const STEPS = 256

/** An effect on one device. Its picture is a function of the time alone. */
export class Play {
  /** How much faster than usual it runs: a third at speed 0, three times at 100. */
  readonly rate: number
  private readonly circle: readonly Light[]

  constructor(
    readonly effect: Effect,
    readonly places: Places,
  ) {
    this.rate = 9 ** (effect.speed / 100) / 3
    this.circle = circle(effect.colours)
  }

  /** Every LED at the time `t` (in seconds at the usual speed), at `level` (0 to 1) of its brightness. */
  colours(t: number, level: number): Rgb[] {
    return this.places.spots.map(({ at, seed }) => {
      const [colour, light] = this.light(t, at, seed)
      return lit(colour, light * level)
    })
  }

  /** Its colours side by side, without movement. */
  still(level: number): Rgb[] {
    const place = hasPlace(this.effect.kind)
    return this.places.spots.map(({ at }) => lit(place ? this.ramp(at) : this.round(0), level))
  }

  /** The colour at `at` of the closed circle, where 1 is 0 again. */
  private round(at: number): Light {
    return this.circle[Math.floor(mod(at, 1) * STEPS) % STEPS] ?? [0, 0, 0]
  }

  /** The colour at `at` from the first colour (0) to the last one (1). */
  private ramp(at: number) {
    const n = Math.max(1, this.effect.colours.length)
    return this.round((clamp(at) * (n - 1)) / n)
  }

  /** Colour number `i`, counted round and round. */
  private nth(i: number) {
    const n = Math.max(1, this.effect.colours.length)
    return this.round((Math.floor(mod(i, n)) + 0.001) / n)
  }

  private light(t: number, at: number, seed: number): readonly [Light, number] {
    const size = this.effect.size / 100
    const { gap } = this.places
    // how much of the light goes away
    const floor = (light: number) => 1 - size * (1 - light)
    // four times its colours at size 0, a quarter of them at 100
    const x = at * 4 ** (1 - 2 * size)
    switch (this.effect.kind) {
      case 'breathing': {
        const breath = t / 5
        const light = (Math.exp(wave(breath)) - 1 / Math.E) / (Math.E - 1 / Math.E)
        return [this.nth(breath + 0.5), floor(light)]
      }
      case 'heartbeat': {
        const beat = t / 2
        const u = mod(beat, 1)
        const pulse = (middle: number) => Math.exp(-(((u - middle) / 0.055) ** 2))
        return [this.nth(beat), floor(Math.min(1, pulse(0.15) + 0.7 * pulse(0.38)))]
      }
      case 'cycle':
        return [this.round(t / 24), 1]
      case 'wave':
        return [this.round(x - t / 8), 1]
      case 'drift': {
        const place = x - t / 14 + 0.18 * wave(x * 0.7 + t / 23 + 0.25)
        return [this.round(place), 0.6 + 0.4 * wave(x * 1.3 - t / 9 + 0.3 * wave(t / 31))]
      }
      case 'aurora': {
        const light = noise(x * 4 + t / 20, t / 5, 23)
        return [this.ramp(noise(x * 2.5, t / 9, 11)), 0.04 + 0.96 * smooth((light - 0.2) / 0.6)]
      }
      case 'ocean': {
        const swell = wave(x + t / 11) + wave(1.7 * x - t / 14) + wave(0.6 * x + t / 19 + 0.3)
        const height = swell / 6 + 0.5
        const foam = 0.55 * smooth((height - 0.78) / 0.2)
        const [r, g, b] = this.ramp(height)
        return [[r + (1 - r) * foam, g + (1 - g) * foam, b + (1 - b) * foam], 0.25 + 0.75 * height]
      }
      case 'twinkle': {
        const all = t / (3 + 3 * hash(seed, 1)) + 7 * hash(seed, 2)
        const turn = Math.floor(all)
        const u = all - turn
        const on = hash(seed, turn * 2 + 3) < 0.1 + 0.9 * size
        const light = u < 0.25 ? smooth(u / 0.25) : ((1 - u) / 0.75) ** 2
        return [this.nth(64 * hash(seed, turn * 2 + 4)), on ? 0.03 + 0.97 * light : 0.03]
      }
      case 'comet': {
        const tail = Math.max(0.1 + 0.9 * size, 1.5 * gap)
        const lap = t / 4 - at
        const behind = mod(lap, 1)
        // the head comes up softly, not in one picture
        const head = Math.min(0.2, Math.max(0.02, 0.75 * gap))
        const front = smooth((behind - 1 + head) / head)
        const light = Math.max(0, 1 - behind / tail) ** 2
        return [this.nth(front > light ? lap + head : lap), Math.max(light, front)]
      }
      case 'scanner': {
        const turn = t / 5
        const width = Math.max(0.08 + 0.5 * size, 0.9 * gap)
        return [this.nth(2 * turn), smooth(1 - Math.abs(at - (0.5 - 0.5 * wave(turn))) / width)]
      }
      case 'ripple': {
        const drops = t / 2.2
        const width = Math.max(0.05 + 0.25 * size, 0.8 * gap)
        let colour = this.round(0)
        let light = 0
        for (let k = 0; k < 3; k++) {
          const drop = Math.floor(drops) - k
          const age = drops - drop
          const ring = 1 - Math.abs(Math.abs(at - hash(drop, 5)) - 0.35 * age) / width
          const one = smooth(ring) * (1 - age / 3) * smooth(age / 0.15)
          if (one > light) [colour, light] = [this.nth(drop), one]
        }
        return [colour, 0.02 + 0.98 * light]
      }
      case 'fire': {
        const heat = floor(smooth(0.65 * noise(at * 7, t / 0.9, 31) + 0.35 * noise(at * 17, t / 0.4, 37)))
        return [this.ramp(heat), 0.12 + 0.88 * heat]
      }
    }
  }
}

/** `colours` as a closed circle in linear light, so that nothing gets muddy between them. */
function circle(colours: readonly Rgb[]): Light[] {
  const linear = (colours.length ? colours : [WHITE]).map((c) => c.map(toLinear))
  return Array.from({ length: STEPS }, (_, step) => {
    const place = (step / STEPS) * linear.length
    const i = Math.floor(place)
    const mix = (c: number) => {
      const a = linear[i]?.[c] ?? 0
      return a + ((linear[(i + 1) % linear.length]?.[c] ?? 0) - a) * (place - i)
    }
    return [mix(0), mix(1), mix(2)]
  })
}

/** `colour` as an LED value at `light`. The value is what is dimmed, as the brightness does it. */
function lit(colour: Light, light: number): Rgb {
  const l = clamp(light)
  return [
    Math.round(fromLinear(colour[0]) * l),
    Math.round(fromLinear(colour[1]) * l),
    Math.round(fromLinear(colour[2]) * l),
  ]
}

const clamp = (v: number) => Math.min(1, Math.max(0, v))
const mod = (v: number, n: number) => ((v % n) + n) % n
/** A swing of one turn: 1 at 0, -1 at a half. */
const wave = (turns: number) => Math.cos(turns * 2 * Math.PI)
/** 0 below 0, 1 above 1, and a soft step in between. */
function smooth(v: number) {
  const c = clamp(v)
  return c * c * (3 - 2 * c)
}

/** A number from 0 to 1 (not 1 itself) that looks random and is always the same for the same input. */
function hash(a: number, b: number) {
  let h = Math.imul(a, 0x9e3779b1) ^ Math.imul(b, 0x85ebca77)
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d)
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39)
  return ((h ^ (h >>> 15)) >>> 8) / 16_777_216
}

/** Soft random hills over the place `x` and the time `y`, 0 to 1. */
function noise(x: number, y: number, seed: number) {
  const [fx, fy] = [Math.floor(x), Math.floor(y)]
  const corner = (dx: number, dy: number) => hash(Math.imul(fx + dx, 7919) + seed, fy + dy)
  const [kx, ky] = [smooth(x - fx), smooth(y - fy)]
  const mix = (a: number, b: number, k: number) => a + (b - a) * k
  return mix(mix(corner(0, 0), corner(1, 0), kx), mix(corner(0, 1), corner(1, 1), kx), ky)
}
