import { useEffect, useRef } from 'react'

/** Marks an element with `data-seen` once it came into view: its icons move once. */
export function useSeen<E extends HTMLElement>() {
  const ref = useRef<E>(null)
  useEffect(() => {
    const element = ref.current
    if (!element) return
    const watcher = new IntersectionObserver(
      ([entry]) => {
        if (!entry?.isIntersecting) return
        element.dataset.seen = ''
        watcher.disconnect()
      },
      { threshold: 0.6 },
    )
    watcher.observe(element)
    return () => watcher.disconnect()
  }, [])
  return ref
}
