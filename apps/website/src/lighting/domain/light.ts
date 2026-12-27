// What every device shows, and what the panel does to it. Every change makes a new `Light`.
import { average, type Rgb, same, WHITE } from './colour'
import { DEVICES, type DeviceId } from './devices'
import { type Effect, type EffectKind, palette, startEffect } from './effect'

/** Still colours, blended along the device, or an effect that began (or was changed) at a time. */
export type Look =
  | { readonly still: readonly Rgb[] }
  | {
      readonly effect: Effect
      /** It runs over all devices that show it, one after the other. */
      readonly across: boolean
      /** How far it was at `since`, in seconds at its usual speed. */
      readonly done: number
      readonly since: number
    }

export interface DeviceLight {
  readonly look: Look
  readonly on: boolean
  readonly brightness: number
}

export type Choice = 'everything' | DeviceId

export interface Light {
  readonly devices: Readonly<Record<DeviceId, DeviceLight>>
  /** The switch of everything. Off darkens all devices and leaves their own switches as they are. */
  readonly on: boolean
  /** Multiplies the brightness of every device. */
  readonly brightness: number
  /** What the controls act on. */
  readonly chosen: Choice
  /** The profile it came from, while nothing was changed since. */
  readonly profile: string | null
}

const ORANGE: Rgb = [0xff, 0x60, 0x00]
const PINK: Rgb = [0xff, 0x1e, 0x8c]
const PURPLE: Rgb = [0x80, 0x00, 0xff]

interface Profile {
  readonly name: string
  readonly tile: readonly Rgb[]
  readonly look: (id: DeviceId, now: number) => Look
}

const running = (effect: Effect, now: number, across = true): Look => ({ effect, across, done: 0, since: now })

export const PROFILES: readonly Profile[] = [
  {
    name: 'Evening',
    tile: palette('Sunset'),
    look: (_, now) => running({ ...startEffect('drift', []), colours: palette('Sunset') }, now),
  },
  { name: 'Focus', tile: [WHITE], look: () => ({ still: [WHITE] }) },
  {
    name: 'Movie night',
    tile: [
      [0, 0x60, 0xff],
      [0x80, 0, 0xff],
    ],
    look: (_, now) =>
      running({ ...startEffect('aurora', []), speed: 25, colours: [[0, 0x60, 0xff], PURPLE, PINK] }, now),
  },
]

function everyDevice(make: (id: DeviceId) => DeviceLight): Record<DeviceId, DeviceLight> {
  return Object.fromEntries(DEVICES.map((d) => [d.id, make(d.id)])) as Record<DeviceId, DeviceLight>
}

export function profileLight(name: string, now: number, chosen: Choice = 'everything'): Light {
  const profile = PROFILES.find((p) => p.name === name)
  const look = (id: DeviceId): Look => profile?.look(id, now) ?? { still: [ORANGE] }
  return {
    devices: everyDevice((id) => ({ look: look(id), on: true, brightness: 100 })),
    on: true,
    brightness: 100,
    chosen,
    profile: name,
  }
}

const colourful = DEVICES.filter((d) => !d.whiteOnly).map((d) => d.id)
const reached = (light: Light): readonly DeviceId[] =>
  light.chosen === 'everything' ? DEVICES.map((d) => d.id) : [light.chosen]

function change(
  light: Light,
  ids: readonly DeviceId[],
  to: (d: DeviceLight, id: DeviceId) => Partial<DeviceLight>,
): Light {
  const devices = { ...light.devices }
  for (const id of ids) devices[id] = { ...devices[id], ...to(devices[id], id) }
  return { ...light, devices, profile: null }
}

export const colours = (look: Look): readonly Rgb[] => ('still' in look ? look.still : look.effect.colours)

export const isWhiteOnly = (choice: Choice) => DEVICES.some((d) => d.id === choice && d.whiteOnly)

/** Turns on what was switched off or dimmed to nothing, so that it is seen. */
function lightUp(light: Light, choice: Choice): Light {
  const master = { ...light, on: true, brightness: light.brightness || 100 }
  if (choice === 'everything') return master
  const { brightness } = light.devices[choice]
  return change(master, [choice], () => ({ on: true, brightness: brightness || 100 }))
}

/** With everything chosen, devices that were switched off stay off. */
export function withColour(light: Light, colour: Rgb): Light {
  return change(lightUp(light, light.chosen), reached(light), () => ({ look: { still: [colour] } }))
}

export function withEffect(light: Light, kind: EffectKind, now: number): Light {
  const across = light.chosen === 'everything'
  const from = light.chosen === 'everything' ? 'mainboard' : light.chosen
  const effect = startEffect(kind, colours(light.devices[from].look))
  return change(lightUp(light, light.chosen), reached(light), () => ({ look: running(effect, now, across) }))
}

/** Changes the settings of the effect; it goes on from where it is. */
export function withSetting(light: Light, setting: Partial<Pick<Effect, 'speed' | 'colours'>>, now: number): Light {
  return change(light, reached(light), ({ look }) =>
    'still' in look
      ? {}
      : { look: { ...look, effect: { ...look.effect, ...setting }, done: timeOf(look, now), since: now } },
  )
}

/** How far an effect is at `now`. */
export const timeOf = (look: Exclude<Look, { still: unknown }>, now: number) =>
  look.done + (Math.max(0, now - look.since) * 9 ** (look.effect.speed / 100)) / 3

export function withBrightness(light: Light, brightness: number): Light {
  if (light.chosen === 'everything') return { ...light, brightness, profile: null }
  return change(light, [light.chosen], () => ({ brightness }))
}

export function withOn(light: Light, choice: Choice, on: boolean): Light {
  if (on) return { ...lightUp(light, choice), profile: null }
  if (choice === 'everything') return { ...light, on, profile: null }
  return change(light, [choice], () => ({ on }))
}

/** Brightness 0 is off too. */
export function isOn(light: Light, choice: Choice) {
  const master = light.on && light.brightness > 0
  if (choice === 'everything') return master
  const { on, brightness } = light.devices[choice]
  return master && on && brightness > 0
}

export const shownBrightness = (light: Light) =>
  light.chosen === 'everything' ? light.brightness : light.devices[light.chosen].brightness

/** What the controls show of the choice: the graphics card counts only when it is chosen itself. */
const looks = (light: Light) =>
  (light.chosen === 'everything' ? colourful : [light.chosen]).map((id) => light.devices[id].look)

/** The one effect of what is chosen; `null` without one, `undefined` when they differ. */
export function shownEffect(light: Light): EffectKind | null | undefined {
  const kinds = new Set(looks(light).map((l) => ('still' in l ? null : l.effect.kind)))
  return kinds.size === 1 ? [...kinds][0] : undefined
}

export function shownSetting(light: Light): Effect | null {
  const [first] = looks(light)
  return shownEffect(light) && first && !('still' in first) ? first.effect : null
}

/** The one colour of what is chosen, `null` if there are several. */
export function shownColour(light: Light): Rgb | null {
  const all = looks(light).flatMap(colours)
  const [first] = all
  return first && all.every((c) => same(c, first)) ? first : null
}

/** One colour that stands for what is chosen. */
export const meanColour = (light: Light) => average(looks(light).flatMap(colours))
