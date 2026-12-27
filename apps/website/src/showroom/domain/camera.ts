// Where the camera stands at each part of the page.
import type { DeviceId } from '../../lighting/domain/devices'
import type { Point } from './desk'

export interface Station {
  /** What it looks at. */
  readonly target: Point
  /** From where, in radians: round the desk and up. */
  readonly round: number
  readonly up: number
  /** The width and height around the target that has to fit into the frame. */
  readonly fits: readonly [number, number]
  /** The frame on the screen: its middle and its size, as parts of the screen. */
  readonly frame: readonly [x: number, y: number, width: number, height: number]
}

export const STATIONS = ['hero', 'effects', 'devices', 'download'] as const
export type StationName = (typeof STATIONS)[number]

const WIDE: Record<StationName, Station> = {
  hero: { target: [0, 1.75, 0.9], round: -0.3, up: 0.2, fits: [5.6, 6], frame: [0.5, 0.585, 0.54, 0.79] },
  effects: { target: [0.55, 2.5, -0.6], round: 0.42, up: 0.1, fits: [4.6, 5.2], frame: [0.76, 0.53, 0.46, 0.86] },
  devices: { target: [0, 1.6, 0.9], round: 0.1, up: 0.42, fits: [9.6, 6.2], frame: [0.27, 0.53, 0.52, 0.7] },
  download: { target: [0.3, 1.75, 0.9], round: -0.42, up: 0.1, fits: [6.6, 6], frame: [0.7, 0.54, 0.56, 0.82] },
}

const TALL: Record<StationName, Station> = {
  hero: { target: [0, 2, 0.6], round: -0.3, up: 0.2, fits: [5, 6.2], frame: [0.5, 0.39, 0.98, 0.42] },
  effects: { target: [0.4, 2.5, -0.6], round: 0.42, up: 0.1, fits: [4.6, 5.2], frame: [0.5, 0.26, 0.9, 0.36] },
  devices: { target: [0, 1.6, 0.9], round: 0.1, up: 0.42, fits: [9.4, 6.2], frame: [0.5, 0.28, 0.96, 0.34] },
  download: { target: [0, 1.9, 0.9], round: 0.3, up: 0.1, fits: [5.4, 6.2], frame: [0.5, 0.73, 1, 0.42] },
}

/** Close to one device, for the list of devices. */
const CLOSE: Record<DeviceId, Pick<Station, 'target' | 'round' | 'up' | 'fits'>> = {
  mainboard: { target: [0.2, 2.4, -0.6], round: 0.3, up: 0.12, fits: [4.8, 5.2] },
  gpu: { target: [-0.6, 2.05, -0.3], round: -0.28, up: 0.16, fits: [3.4, 2.2] },
  keyboard: { target: [-0.25, 0.1, 3.15], round: -0.22, up: 0.72, fits: [4, 2.4] },
  mouse: { target: [2.5, 0.25, 3.05], round: 0.5, up: 0.5, fits: [1.9, 1.9] },
  speakers: { target: [0, 1.3, 0.35], round: 0, up: 0.16, fits: [10.4, 4] },
}

const mix = (a: number, b: number, k: number) => a + (b - a) * k
const soft = (k: number) => k * k * (3 - 2 * k)

/** The camera at `place` of the page: 1.5 is half way from the second station to the third. */
export function stationAt(place: number, tall: boolean, close: DeviceId | null): Station {
  const all = tall ? TALL : WIDE
  const first = Math.min(STATIONS.length - 1, Math.max(0, Math.floor(place)))
  const at = (i: number): Station => {
    const name = STATIONS[Math.min(STATIONS.length - 1, i)] ?? 'hero'
    return name === 'devices' && close ? { ...all.devices, ...CLOSE[close] } : all[name]
  }
  const [a, b] = [at(first), at(first + 1)]
  const k = soft(Math.min(1, Math.max(0, place - first)))
  return {
    target: [mix(a.target[0], b.target[0], k), mix(a.target[1], b.target[1], k), mix(a.target[2], b.target[2], k)],
    round: mix(a.round, b.round, k),
    up: mix(a.up, b.up, k),
    fits: [mix(a.fits[0], b.fits[0], k), mix(a.fits[1], b.fits[1], k)],
    frame: [
      mix(a.frame[0], b.frame[0], k),
      mix(a.frame[1], b.frame[1], k),
      mix(a.frame[2], b.frame[2], k),
      mix(a.frame[3], b.frame[3], k),
    ],
  }
}

/** How far the camera has to be away so that the station fits into its frame. */
export function distance({ fits, frame }: Station, fov: number, aspect: number) {
  const tan = 2 * Math.tan((fov * Math.PI) / 360)
  return Math.max(fits[1] / (tan * frame[3]), fits[0] / (tan * aspect * frame[2]))
}
