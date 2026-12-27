// The corner next to the clock: the icon that opens the panel, as in Windows.
import { useEffect, useRef, useState } from 'react'
import { Panel } from '../lighting/ui/panel'
import { Logo } from './icons'

export function Dock() {
  /** What the visitor wants; until then the panel is open in the first screen, if there is room beside it. */
  const [wanted, setWanted] = useState<boolean | null>(null)
  const [room, setRoom] = useState(true)
  const [time, setTime] = useState<Date | null>(null)
  const icon = useRef<HTMLButtonElement>(null)
  const dock = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const wide = matchMedia('(min-width: 64rem) and (min-height: 50rem)')
    const look = () => setRoom(wide.matches && scrollY < innerHeight * 0.45)
    look()
    const stop = new AbortController()
    window.addEventListener('scroll', look, { signal: stop.signal, passive: true })
    wide.addEventListener('change', look, { signal: stop.signal })
    setTime(new Date())
    const clock = setInterval(() => setTime(new Date()), 10_000)
    return () => {
      stop.abort()
      clearInterval(clock)
    }
  }, [])

  const open = wanted ?? room

  useEffect(() => {
    const stop = new AbortController()
    const { signal } = stop
    // on the whole dock: after opening it, the focus is still on the icon
    dock.current?.addEventListener(
      'keydown',
      (e) => {
        if (e.key !== 'Escape' || e.defaultPrevented || !open) return
        setWanted(false)
        icon.current?.focus()
      },
      { signal },
    )
    // on a small screen it lies over the page: a tap beside it closes it
    document.addEventListener(
      'pointerdown',
      (e) => {
        const at = e.target as Element
        if (
          wanted &&
          innerWidth < 1024 &&
          !dock.current?.contains(at) &&
          !at.closest('[role="listbox"], [role="option"]')
        )
          setWanted(false)
      },
      { signal },
    )
    return () => stop.abort()
  }, [wanted, open])

  return (
    <div
      ref={dock}
      data-dock={wanted === null && open ? 'auto' : open ? 'yes' : 'no'}
      className="pointer-events-none fixed inset-x-3 bottom-3 z-20 flex flex-col items-end gap-3 *:pointer-events-auto sm:left-auto sm:w-[372px]"
    >
      <div className="max-h-[calc(100svh-9.5rem)] w-full overflow-y-auto overscroll-contain rounded-xl shadow-2xl [scrollbar-width:thin] lg:max-h-[calc(100svh-5.5rem)]">
        <Panel id="panel" />
      </div>
      <button
        ref={icon}
        type="button"
        aria-expanded={open}
        aria-controls="panel"
        onClick={() => setWanted(!open)}
        className="flex h-12 cursor-pointer items-center gap-3 rounded-xl border border-border-strong bg-bg pr-4 pl-2.5 text-text hover:bg-hover"
      >
        <Logo />
        <span className="text-sm sm:sr-only">
          <span className="sr-only">CaseControl </span>
          Panel
        </span>
        <span className="min-w-10 text-sm tabular-nums max-sm:hidden">
          {time?.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) ?? ''}
        </span>
      </button>
    </div>
  )
}
