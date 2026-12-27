/** A colour as an LED gets it: red, green and blue from 0 to 255. */
export type Rgb = readonly [number, number, number]

export const BLACK: Rgb = [0, 0, 0]
export const WHITE: Rgb = [255, 255, 255]

const channel = (v: number) => Math.round(Math.min(255, Math.max(0, v)))

export const toHex = (c: Rgb) => `#${c.map((v) => channel(v).toString(16).padStart(2, '0')).join('')}`.toUpperCase()

/** `#RRGGBB` or `#RGB`, with or without the `#`; `null` for anything else. */
export function parseHex(text: string): Rgb | null {
  let digits = text.trim().replace(/^#/, '')
  if (/^[0-9a-f]{3}$/i.test(digits)) digits = digits.replace(/./g, '$&$&')
  if (!/^[0-9a-f]{6}$/i.test(digits)) return null
  const v = Number.parseInt(digits, 16)
  return [v >> 16, (v >> 8) & 255, v & 255]
}

export const same = (a: Rgb, b: Rgb) => a[0] === b[0] && a[1] === b[1] && a[2] === b[2]

/** A channel as linear light, 0 to 1. */
export function toLinear(v: number) {
  const c = v / 255
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
}

/** Linear light as a channel. */
export function fromLinear(light: number) {
  const l = Math.min(1, Math.max(0, light))
  return Math.round((l <= 0.0031308 ? l * 12.92 : 1.055 * l ** (1 / 2.4) - 0.055) * 255)
}

/** What several LEDs look like from far away. */
export function average(colours: readonly Rgb[]): Rgb {
  if (!colours.length) return BLACK
  const sum = [0, 0, 0]
  for (const c of colours) for (const i of [0, 1, 2]) sum[i] = (sum[i] ?? 0) + toLinear(c[i] ?? 0)
  const [r = 0, g = 0, b = 0] = sum.map((v) => fromLinear(v / colours.length))
  return [r, g, b]
}

/** The colour disc: the angle is the hue (0 to 360), the way from the middle the saturation (0 to 1), at full light. */
export function discToRgb(hue: number, saturation: number): Rgb {
  const at = (n: number) => {
    const k = (n + hue / 60) % 6
    return channel(255 * (1 - saturation * Math.max(0, Math.min(k, 4 - k, 1))))
  }
  return [at(5), at(3), at(1)]
}

export function rgbToDisc([r, g, b]: Rgb) {
  const max = Math.max(r, g, b)
  const range = max - Math.min(r, g, b)
  if (!range) return { hue: 0, saturation: 0 }
  const turn = max === r ? (g - b) / range : max === g ? 2 + (b - r) / range : 4 + (r - g) / range
  return { hue: (turn * 60 + 360) % 360, saturation: range / max }
}
