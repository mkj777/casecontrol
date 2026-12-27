import { type RefObject, useEffect, useLayoutEffect, useSyncExternalStore } from 'react'
import { Show } from '../application/show'
import { clock, createLightStore } from '../application/store'
import { toHex } from '../domain/colour'
import { colours, type Light } from '../domain/light'

export const light = createLightStore()

export const useLight = () => useSyncExternalStore(light.subscribe, light.get, light.get)

export const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches

/**
 * Calls `draw` about 30 times a second, like the app, while the element can be seen and the light moves; else once for
 * every change.
 */
export function useShow(
  ref: RefObject<HTMLElement | null>,
  draw: (show: Show, light: Light, now: number, moving: boolean) => void,
) {
  useEffect(() => {
    const show = new Show()
    let seen = false
    let frame = 0
    let last = 0
    const once = () => draw(show, light.get(), clock(), !still())
    const tick = (time: number) => {
      frame = requestAnimationFrame(tick)
      if (time - last < 30) return
      last = time
      once()
    }
    const run = () => {
      cancelAnimationFrame(frame)
      const moves = Object.values(light.get().devices).some((d) => !('still' in d.look))
      if (seen) once()
      if (seen && moves && !still()) frame = requestAnimationFrame(tick)
    }
    const watcher = new IntersectionObserver(([entry]) => {
      seen = entry?.isIntersecting ?? false
      run()
    })
    if (ref.current) watcher.observe(ref.current)
    const stop = light.subscribe(run)
    return () => {
      cancelAnimationFrame(frame)
      watcher.disconnect()
      stop()
    }
  }, [ref, draw])
}

/** Gives the icons the colours of the light: three of them, for the whole page. */
export function useLightColours() {
  const { devices } = useLight()
  const { look } = devices.mainboard
  useLayoutEffect(() => {
    const all = colours(look)
    for (const [i, name] of ['a', 'b', 'c'].entries()) {
      const colour = all[Math.round((i / 2) * (all.length - 1))]
      if (colour) document.documentElement.style.setProperty(`--light-${name}`, toHex(colour))
    }
  }, [look])
}
