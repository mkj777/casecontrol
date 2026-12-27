import { useRef } from 'react'
import type { Show } from '../application/show'
import type { Rgb } from '../domain/colour'
import type { Light } from '../domain/light'
import { useShow } from './light'

const LEDS = 14
/** A lamp that is off can still be seen. */
const css = (c: Rgb) => `rgb(${c.map((v) => Math.max(38, Math.round(v))).join(' ')})`

/** The name as a lamp that shows the chosen light. */
export function Brand({ className }: { className: string }) {
  const ref = useRef<HTMLSpanElement>(null)
  const draw = useRef((show: Show, light: Light, now: number, moving: boolean) => {
    const stops = show.sign(light, LEDS, now, moving).map(css)
    if (ref.current) ref.current.style.backgroundImage = `linear-gradient(90deg, ${stops.join(', ')})`
  }).current
  useShow(ref, draw)
  return (
    <span ref={ref} className={`brand ${className}`}>
      Case
      <wbr className="sm:hidden" />
      Control
    </span>
  )
}
