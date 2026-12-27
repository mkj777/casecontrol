import { useEffect, useState } from 'react'
import type { DeviceId } from '../lighting/domain/devices'
import { useLightColours } from '../lighting/ui/light'
import { AUTHOR, AUTHOR_SITE, DOWNLOAD, LICENCE, SOURCE } from '../product/domain/facts'
import { Devices, Effects, Facts, GetIt, Hero, HomeAssistant, Questions } from '../product/ui/sections'
import { Backdrop } from '../showroom/ui/backdrop'
import { Dock } from './dock'
import { Logo } from './icons'

const PARTS = [
  ['#effects', 'Effects'],
  ['#devices', 'Devices'],
  ['#app', 'The app'],
  ['#home-assistant', 'Home Assistant'],
  ['#questions', 'Questions'],
] as const

export function App() {
  const [close, setClose] = useState<DeviceId | null>(null)
  useLightColours()
  useEffect(() => {
    document.documentElement.dataset.ready = ''
  }, [])
  return (
    <>
      <a
        href="#main"
        className="fixed top-3 left-3 z-50 -translate-y-20 rounded-lg bg-text px-4 py-2 font-bold text-black focus:translate-y-0"
      >
        Skip to content
      </a>
      <header className="fixed inset-x-0 top-0 z-10 bg-black">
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
          <a href={DOWNLOAD} className="rounded-lg bg-text px-4 py-1.5 font-bold text-black hover:bg-white">
            Download
          </a>
        </div>
      </header>
      <Backdrop close={close} />
      <main id="main" tabIndex={-1} className="outline-none">
        <Hero />
        <Effects />
        <Devices onLook={setClose} />
        <div data-covers="" className="relative z-3 bg-day text-ink">
          <Facts />
          <HomeAssistant />
          <Questions />
        </div>
        <GetIt />
      </main>
      <footer className="relative z-3 bg-black">
        <div className="flex flex-wrap items-center gap-x-8 gap-y-3 px-5 pt-8 pb-24 text-muted sm:px-8">
          <p className="mr-auto">
            CaseControl by{' '}
            <a href={AUTHOR_SITE} className="text-text underline underline-offset-4">
              {AUTHOR}
            </a>
          </p>
          <a href={SOURCE} className="hover:text-text">
            Source code
          </a>
          <a href={LICENCE} className="hover:text-text">
            Licence
          </a>
          <a href={`${AUTHOR_SITE}impressum`} className="hover:text-text">
            Imprint
          </a>
          <a href={`${AUTHOR_SITE}datenschutz`} className="hover:text-text">
            Privacy
          </a>
        </div>
      </footer>
      <Dock />
    </>
  )
}
