// The desk: where everything stands and where every LED is. One unit is a decimetre, the desk is y = 0, z comes closer.
import { FANS } from '../../lighting/domain/devices'

export type Point = readonly [number, number, number]

export const CASE = { width: 4.5, height: 4.7, depth: 2.7, foot: 0.18, at: [0, 0, -0.6] as Point }

/** The fans: three that face the glass, three on the floor of the case that blow up, one at the back. */
export const FAN_RADIUS = 0.62
export const FAN_PLACES: readonly { readonly at: Point; readonly turn: Point }[] = [
  ...[3.92, 2.62, 1.32].map((y) => ({ at: [1.42, y, -0.75] as Point, turn: [0, 0, 0] as Point })),
  ...[0.35, -0.92].map((x) => ({ at: [x, 0.62, 0.05] as Point, turn: [-Math.PI / 2, 0, 0] as Point })),
  { at: [-2.0, 3.72, -0.3], turn: [0, Math.PI / 2, 0] },
  { at: [-2.0, 2.32, -0.3], turn: [0, Math.PI / 2, 0] },
].slice(0, FANS) as { at: Point; turn: Point }[]

/** The strip runs round the inside of the large glass. */
export const STRIP_PATH: readonly Point[] = [
  [-2.1, 0.36, 1.16],
  [-2.1, 4.74, 1.16],
  [2.1, 4.74, 1.16],
  [2.1, 0.36, 1.16],
]

export const KEYBOARD = { at: [-0.25, 0, 3.15] as Point, pitch: 0.235, tilt: 0.09 }

const ROWS: readonly (readonly [string, number][])[] = [
  ['Esc', ...'1234567890-='].map((k) => [k, 1] as [string, number]).concat([['←', 2]]),
  [['Tab', 1.5], ...[...'QWERTYUIOP[]'].map((k) => [k, 1] as [string, number]), ['\\', 1.5]],
  [['Caps', 1.75], ...[..."ASDFGHJKL;'"].map((k) => [k, 1] as [string, number]), ['Enter', 2.25]],
  [['Shift', 2.25], ...[...'ZXCVBNM,./'].map((k) => [k, 1] as [string, number]), ['Shift', 2.75]],
  [
    ['Ctrl', 1.25],
    ['Win', 1.25],
    ['Alt', 1.25],
    ['', 6.25],
    ['Alt', 1.25],
    ['Menu', 1.25],
    ['Ctrl', 1.25],
    ['Fn', 1.25],
  ],
]

/** The keys in the order of the keyboard's LEDs: legend, middle and width in units of one key. */
export const KEYS = ROWS.flatMap((row, y) => {
  let x = 0
  return row.map(([legend, width]) => {
    x += width
    return { legend, width, x: x - width / 2 - 7.5, y: y - 2 }
  })
})

export const MOUSE: Point = [2.55, 0, 3.05]
export const SPEAKERS: readonly Point[] = [
  [-4.15, 0, 0.35],
  [4.15, 0, 0.35],
]
