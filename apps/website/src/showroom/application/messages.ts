import type { DeviceId } from '../../lighting/domain/devices'
import type { Light } from '../../lighting/domain/light'

/** What the page tells the desk. */
export interface View {
  light: Light
  width: number
  height: number
  /** Device pixels per CSS pixel. */
  density: number
  /** Where on the page it is, see `stationAt`. */
  place: number
  /** The pointer, -1 to 1 from the middle. */
  pointer: [number, number]
  /** The device that is looked at. */
  close: DeviceId | null
  /** Nothing moves by itself. */
  still: boolean
  /** It cannot be seen. */
  hidden: boolean
}

export type ToDesk = { canvas: OffscreenCanvas; view: View; always: boolean; small: boolean } | { view: Partial<View> }

/** `shown` after the first picture, `unable` without WebGL or when it is too slow. */
export type FromDesk = 'shown' | 'unable'
