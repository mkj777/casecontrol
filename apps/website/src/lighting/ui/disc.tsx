import type { KeyboardEvent, PointerEvent } from 'react'
import { discToRgb, type Rgb, rgbToDisc, toHex } from '../domain/colour'
import { light } from './light'

/** The colour disc: the angle is the hue, the distance from the middle the saturation. */
export function Disc({ colour, marked, disabled }: { colour: Rgb; marked: boolean; disabled: boolean }) {
  const { hue, saturation } = rgbToDisc(colour)

  function pick(event: PointerEvent<HTMLDivElement>, dragging: boolean) {
    const box = event.currentTarget.getBoundingClientRect()
    const x = (event.clientX - box.left) / box.width - 0.5
    const y = 0.5 - (event.clientY - box.top) / box.height
    const angle = (Math.atan2(y, x) * 180) / Math.PI
    // the outermost ring is all pure colour, so that pure colours are easy to hit
    light.setColour(discToRgb((angle + 360) % 360, Math.min(1, Math.hypot(x, y) / 0.46)), dragging)
  }
  function press(event: KeyboardEvent) {
    const step = event.shiftKey ? 5 : 1
    const [h, s] =
      { ArrowRight: [2, 0], ArrowLeft: [-2, 0], ArrowUp: [0, 0.02], ArrowDown: [0, -0.02] }[event.key] ?? []
    if (h === undefined || s === undefined || disabled) return
    event.preventDefault()
    light.setColour(discToRgb((hue + h * step + 360) % 360, Math.min(1, Math.max(0, saturation + s * step))))
  }

  const angle = (hue * Math.PI) / 180
  return (
    <div className="relative size-38">
      <div
        role="slider"
        tabIndex={disabled ? -1 : 0}
        aria-label="Hue and saturation"
        aria-valuemin={0}
        aria-valuemax={360}
        aria-valuenow={Math.round(hue)}
        aria-valuetext={`Hue ${Math.round(hue)} degrees, saturation ${Math.round(saturation * 100)} %`}
        aria-disabled={disabled}
        className={`disc size-full touch-none rounded-full ${disabled ? 'pointer-events-none opacity-25' : 'cursor-crosshair'}`}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId)
          pick(e, false)
        }}
        onPointerMove={(e) => e.currentTarget.hasPointerCapture(e.pointerId) && pick(e, true)}
        onPointerUp={() => light.endDrag()}
        onKeyDown={press}
      />
      {marked && !disabled && (
        <span
          className="pointer-events-none absolute size-4 -translate-1/2 rounded-full border-2 border-white shadow-[0_0_0_1.5px_#000]"
          style={{
            left: `${50 + Math.cos(angle) * saturation * 46}%`,
            top: `${50 - Math.sin(angle) * saturation * 46}%`,
            background: toHex(colour),
          }}
        />
      )}
      {disabled && <span className="absolute inset-0 grid place-content-center text-sm text-text">White only</span>}
    </div>
  )
}
