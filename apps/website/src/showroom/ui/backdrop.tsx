// The desk behind the page. It is decoration: everything the page says and does works without it.
import { useEffect, useRef, useState } from 'react'
import type { DeviceId } from '../../lighting/domain/devices'
import { light, still } from '../../lighting/ui/light'
import type { FromDesk, ToDesk, View } from '../application/messages'
import { canShow } from '../application/start'

type State = 'waiting' | 'running' | 'still' | 'paused' | 'picture'

/** Where the page is, counted in stations: the elements with `data-station`, in their order. */
function placeOf(stations: readonly HTMLElement[]) {
  let place = 0
  stations.forEach((s, i) => {
    if (i) place += Math.min(1, Math.max(0, 1 - (s.getBoundingClientRect().top / innerHeight - 0.08) / 0.8))
  })
  return place
}

/** Whether the parts with a ground of their own (`data-covers`) fill the screen. */
const isCovered = (covers: readonly HTMLElement[]) =>
  covers.some((c) => {
    const box = c.getBoundingClientRect()
    return box.top <= 0 && box.bottom >= innerHeight
  })

export function Backdrop({ close }: { close: DeviceId | null }) {
  const holder = useRef<HTMLDivElement>(null)
  const worker = useRef<Worker | null>(null)
  /** For the worker that starts after a device was already picked. */
  const picked = useRef(close)
  const [state, setState] = useState<State>('waiting')

  useEffect(() => {
    const nav = navigator as Navigator & { connection?: { saveData?: boolean } }
    const always = new URLSearchParams(location.search).get('desk') === 'always'
    if (!canShow({ always, offscreen: 'OffscreenCanvas' in window, savesData: nav.connection?.saveData ?? false }))
      return setState('picture')

    const stations = [...document.querySelectorAll<HTMLElement>('[data-station]')]
    const covers = [...document.querySelectorAll<HTMLElement>('[data-covers]')]
    const motion = matchMedia('(prefers-reduced-motion: reduce)')
    const stop = new AbortController()
    const { signal } = stop
    let shown = false
    let hidden = false
    let asked = 0

    const look = (): Omit<View, 'light' | 'close'> => {
      hidden = document.hidden || isCovered(covers)
      return {
        width: holder.current?.clientWidth || innerWidth,
        height: holder.current?.clientHeight || innerHeight,
        density: devicePixelRatio,
        place: placeOf(stations),
        pointer: [0, 0],
        still: motion.matches,
        hidden,
      }
    }
    const tell = (view: Partial<View>) => worker.current?.postMessage({ view } satisfies ToDesk)
    const report = () => shown && setState(hidden ? 'paused' : motion.matches ? 'still' : 'running')
    const moved = () => {
      asked ||= requestAnimationFrame(() => {
        asked = 0
        const { pointer: _, ...view } = look()
        tell(view)
        report()
      })
    }

    function begin() {
      if (signal.aborted) return
      const canvas = document.createElement('canvas')
      canvas.className = 'size-full'
      holder.current?.append(canvas)
      const offscreen = canvas.transferControlToOffscreen()
      const desk = new Worker(new URL('../infrastructure/desk.worker.ts', import.meta.url), {
        type: 'module',
        name: 'desk',
      })
      worker.current = desk
      const unable = () => {
        desk.terminate()
        worker.current = null
        canvas.remove()
        stop.abort()
        setState('picture')
      }
      desk.onerror = unable
      desk.onmessage = ({ data }: MessageEvent<FromDesk>) => {
        if (data === 'unable') return unable()
        shown = true
        report()
      }
      const small = Math.min(innerWidth, innerHeight) < 700 || matchMedia('(pointer: coarse)').matches
      const view: View = { ...look(), light: light.get(), close: picked.current }
      desk.postMessage({ canvas: offscreen, view, always, small } satisfies ToDesk, [offscreen])

      signal.addEventListener(
        'abort',
        light.subscribe(() => tell({ light: light.get() })),
      )
      window.addEventListener('scroll', moved, { signal, passive: true })
      window.addEventListener('resize', moved, { signal })
      document.addEventListener('visibilitychange', moved, { signal })
      motion.addEventListener('change', moved, { signal })
      window.addEventListener(
        'pointermove',
        (e) => {
          if (e.pointerType === 'mouse' && !hidden && !still())
            tell({ pointer: [(e.clientX / innerWidth) * 2 - 1, (e.clientY / innerHeight) * 2 - 1] })
        },
        { signal, passive: true },
      )
    }

    // first the page, then the desk
    const idle = () =>
      'requestIdleCallback' in window ? requestIdleCallback(begin, { timeout: 1500 }) : setTimeout(begin, 200)
    if (document.readyState === 'complete') idle()
    else window.addEventListener('load', idle, { signal, once: true })

    return () => {
      stop.abort()
      cancelAnimationFrame(asked)
      worker.current?.terminate()
      worker.current = null
      holder.current?.querySelector('canvas')?.remove()
    }
  }, [])

  useEffect(() => {
    picked.current = close
    worker.current?.postMessage({ view: { close } } satisfies ToDesk)
  }, [close])

  return (
    <div
      ref={holder}
      data-desk={state}
      aria-hidden="true"
      className={`pointer-events-none inset-x-0 top-0 z-2 h-lvh ${state === 'picture' ? 'absolute' : 'fixed'}`}
    >
      {state === 'picture' && (
        <picture>
          <source media="(max-aspect-ratio: 1)" srcSet="/desk-tall.webp" />
          <img src="/desk-wide.webp" alt="" className="size-full object-cover" />
        </picture>
      )}
    </div>
  )
}
