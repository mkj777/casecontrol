// The five devices CaseControl was built with, in the order of its list.
import type { Zone } from './effect'

/** The keys of a 60 % keyboard on its grid of 14 columns; `null` is where a wide key hides the place. */
const KEYS: readonly (0 | 1)[][] = [
  [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
  [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
  [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1],
  [1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1],
  [1, 1, 1, 0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 1],
]
let key = 0
const map = KEYS.flat().map((there) => (there ? key++ : null))

/** Fans in the case, and the LEDs in the ring of each. */
export const FANS = 7
export const FAN_LEDS = 16
export const STRIP_LEDS = 36

export const DEVICES = [
  {
    id: 'mainboard',
    name: 'Mainboard',
    whiteOnly: false,
    zones: [
      { kind: 'linear', leds: FANS * FAN_LEDS },
      { kind: 'linear', leds: STRIP_LEDS },
    ],
  },
  { id: 'gpu', name: 'Graphics card', whiteOnly: true, zones: [{ kind: 'linear', leds: 2 }] },
  { id: 'keyboard', name: 'Keyboard', whiteOnly: false, zones: [{ kind: 'matrix', leds: key, width: 14, map }] },
  { id: 'mouse', name: 'Mouse', whiteOnly: false, zones: [{ kind: 'linear', leds: 1 }] },
  { id: 'speakers', name: 'Speakers', whiteOnly: false, zones: [{ kind: 'linear', leds: 4 }] },
] as const satisfies readonly { id: string; name: string; whiteOnly: boolean; zones: readonly Zone[] }[]

export type DeviceId = (typeof DEVICES)[number]['id']
export type Device = (typeof DEVICES)[number]

export const ledCount = (device: Device) => device.zones.reduce((n, z) => n + z.leds, 0)
