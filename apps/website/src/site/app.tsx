import { useEffect, useState } from 'react'
import type { DeviceId } from '../lighting/domain/devices'
import { useLightColours } from '../lighting/ui/light'
import { AUTHOR, AUTHOR_SITE, LICENCE, SOURCE } from '../product/domain/facts'
import { Devices, Effects, Facts, GetIt, Hero, HomeAssistant, Questions } from '../product/ui/sections'
import { Backdrop } from '../showroom/ui/backdrop'
import { Dock } from './dock'
import { Header } from './header'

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
        className="fixed top-3 left-3 z-50 -translate-y-20 rounded-lg bg-text px-4 py-2 font-bold text-black focus:translate-y-0 focus-visible:outline-text!"
      >
        Skip to content
      </a>
      <Header />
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
