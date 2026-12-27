// The bar at the top. It stays away while one of the page's own download buttons can be seen, so that there is never a
// second one; the keyboard still reaches it.
import { useEffect, useState } from 'react'
import { DOWNLOAD } from '../product/domain/facts'
import { Logo } from './icons'

const PARTS = [
  ['#effects', 'Effects'],
  ['#devices', 'Devices'],
  ['#app', 'The app'],
  ['#home-assistant', 'Home Assistant'],
  ['#questions', 'Questions'],
] as const

export function Header() {
  const [away, setAway] = useState(true)

  useEffect(() => {
    const seen = new Set<Element>()
    const watch = new IntersectionObserver((changes) => {
      for (const { target, isIntersecting } of changes) seen[isIntersecting ? 'add' : 'delete'](target)
      setAway(seen.size > 0)
    })
    for (const button of document.querySelectorAll('main [data-download]')) watch.observe(button)
    return () => watch.disconnect()
  }, [])

  return (
    <header data-away={away ? '' : undefined} className="site-header fixed inset-x-0 top-0 z-10 bg-black">
      <div className="flex h-16 items-center gap-8 px-5 sm:px-8">
        <a href="#main" className="display mr-auto flex items-center gap-3 rounded-md text-xl">
          <Logo size={34} />
          CaseControl
        </a>
        <nav aria-label="Parts of this page" className="hidden gap-7 lg:flex">
          {PARTS.map(([to, name]) => (
            <a key={to} href={to} className="rounded-sm text-muted hover:text-text">
              {name}
            </a>
          ))}
        </nav>
        <a
          href={DOWNLOAD}
          className="rounded-lg bg-text px-4 py-1.5 font-bold text-black hover:bg-white focus-visible:outline-text!"
        >
          Download
        </a>
      </div>
    </header>
  )
}
