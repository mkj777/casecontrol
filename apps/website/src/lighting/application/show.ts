import { type Rgb, same } from '../domain/colour'
import { DEVICES, type DeviceId, ledCount } from '../domain/devices'
import { type Effect, Play, places, room } from '../domain/effect'
import { colours, type Light, type Look, timeOf } from '../domain/light'

export type Picture = Record<DeviceId, Rgb[]>

/** Turns the `Light` into the colour of every LED. The page and the worker of the desk each have one, with one clock. */
export class Show {
  private light: Light | null = null
  private plays = new Map<DeviceId, Play>()
  private signed: { look: Look; play: Play } | null = null

  picture(light: Light, now: number, moving: boolean): Picture {
    if (light !== this.light) this.arrange(light)
    return Object.fromEntries(
      DEVICES.map((device) => {
        const { look, on, brightness } = light.devices[device.id]
        const level = on ? (brightness / 100) * (light.brightness / 100) : 0
        const play = this.plays.get(device.id)
        const leds =
          play && !('still' in look)
            ? moving
              ? play.colours(timeOf(look, now), level)
              : play.still(level)
            : blend(colours(look), ledCount(device), level)
        // white lamps show only how bright it is
        return [device.id, device.whiteOnly ? leds.map(white) : leds]
      }),
    ) as Picture
  }

  /** The brand as a lamp of its own with `count` LEDs: it shows what the mainboard shows, over its whole width. */
  sign(light: Light, count: number, now: number, moving: boolean): Rgb[] {
    const { look, on, brightness } = light.devices.mainboard
    const level = on ? (brightness / 100) * (light.brightness / 100) : 0
    if ('still' in look) return blend(look.still, count, level)
    if (this.signed?.look !== look)
      this.signed = { look, play: new Play(look.effect, places('sign', [{ kind: 'linear', leds: count }], [0, 1])) }
    const { play } = this.signed
    return moving ? play.colours(timeOf(look, now), level) : play.still(level)
  }

  /** Divides the way of an effect among the devices that show it. */
  private arrange(light: Light) {
    this.light = light
    this.plays.clear()
    const lit = DEVICES.filter((d) => light.devices[d.id].on)
    for (const device of lit) {
      const { look } = light.devices[device.id]
      if ('still' in look) continue
      const together = look.across ? lit.filter((d) => isSame(light.devices[d.id].look, look)) : [device]
      const all = together.reduce((n, d) => n + room(d.zones), 0)
      let start = 0
      for (const d of together) {
        if (d.id === device.id) break
        start += room(d.zones)
      }
      const part = [start / all, room(device.zones) / all] as const
      this.plays.set(device.id, new Play(look.effect, places(device.id, device.zones, part)))
    }
  }
}

function isSame(a: Look, b: { effect: Effect; across: boolean; since: number }) {
  if ('still' in a || !a.across) return false
  const [x, y] = [a.effect, b.effect]
  return (
    a.since === b.since &&
    x.kind === y.kind &&
    x.speed === y.speed &&
    x.colours.every((c, i) => same(c, y.colours[i] ?? c))
  )
}

const white = (c: Rgb): Rgb => {
  const v = Math.max(...c)
  return [v, v, v]
}

function blend(stops: readonly Rgb[], leds: number, level: number): Rgb[] {
  return Array.from({ length: leds }, (_, i) => {
    const at = leds > 1 ? (i / (leds - 1)) * (stops.length - 1) : 0
    const a = stops[Math.floor(at)] ?? [0, 0, 0]
    const b = stops[Math.ceil(at)] ?? a
    const mix = (c: 0 | 1 | 2) => Math.round((a[c] + (b[c] - a[c]) * (at % 1)) * level)
    return [mix(0), mix(1), mix(2)]
  })
}
