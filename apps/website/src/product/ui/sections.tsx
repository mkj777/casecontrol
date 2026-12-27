import { type ReactNode, useState } from 'react'
import type { DeviceId } from '../../lighting/domain/devices'
import { Brand } from '../../lighting/ui/brand'
import { EffectList } from '../../lighting/ui/effect-list'
import { DeviceIcon, DownloadIcon, HomeIcon, KeepOutIcon, PlugsIcon, SmallIcon, StillIcon } from '../../site/icons'
import { useSeen } from '../../site/seen'
import { DOWNLOAD, HOME_ASSISTANT_STEPS, QUESTIONS, REPORT_DEVICE, SOURCE, TESTED_DEVICES } from '../domain/facts'

const WIDTH = 'mx-auto w-full max-w-[84rem] px-5 sm:px-8'

function Download({ dark = true }: { dark?: boolean }) {
  return (
    <a
      href={DOWNLOAD}
      data-download=""
      className={`inline-flex h-13 items-center gap-2.5 rounded-xl px-6 text-lg font-bold ${dark ? 'bg-text text-black hover:bg-white focus-visible:outline-text!' : 'bg-ink text-white hover:bg-black'}`}
    >
      <DownloadIcon />
      Download for Windows
    </a>
  )
}

export function Hero() {
  return (
    <section data-station="hero" className="relative h-svh min-h-[38rem]">
      <div className="shade-corner absolute bottom-0 left-0 z-2 h-[30rem] w-[34rem] max-w-full translate-z-0" />
      <h1 className="absolute inset-0">
        <Brand className="relative z-1 px-3 pt-5 sm:px-6 sm:pt-8" />
        <span className="display absolute bottom-58 left-5 z-3 block max-w-[21rem] text-[1.7rem] sm:left-8 lg:bottom-54 lg:text-[2.1rem]">
          RGB lighting for your PC, set from one small panel
        </span>
      </h1>
      <div className="absolute bottom-20 left-5 z-3 max-w-[23rem] pr-5 sm:left-8 lg:bottom-10">
        <p className="mb-4 text-text max-sm:text-base max-sm:leading-snug">
          One colour, one effect or no light at all, on every device at once. Free and open source, for Windows 11.
        </p>
        <Download />
      </div>
    </section>
  )
}

export function Effects() {
  return (
    <section id="effects" data-station="effects" className="relative z-3 pt-[42svh] lg:pt-0">
      <div className={`${WIDTH} shade min-h-svh py-20 lg:py-28`}>
        <div className="lg:w-[52%]">
          <h2 className="display text-4xl sm:text-5xl">Twelve effects, the same on every device</h2>
          <p className="mt-5 mb-9 max-w-[34rem] text-lg">
            CaseControl calculates them itself, so the fans, the keys and the speakers move in step. A wave can run over
            all of them as one. Pick one and look at the desk.
          </p>
          <EffectList />
          <p className="mt-6 max-w-[34rem] text-muted">
            Each has its own speed, up to six colours or one of ten palettes, and a width, depth or direction where that
            means something. None of them flashes.
          </p>
        </div>
      </div>
    </section>
  )
}

export function Devices({ onLook }: { onLook: (id: DeviceId | null) => void }) {
  const [kept, setKept] = useState<DeviceId | null>(null)
  return (
    <section id="devices" data-station="devices" className="relative z-3 pt-[38svh] lg:pt-0">
      <div className={`${WIDTH} shade-left min-h-svh py-20 lg:py-28`}>
        <div className="lg:ml-[52%]">
          <h2 className="display text-4xl sm:text-5xl">Tested on these five devices</h2>
          <p className="mt-5 mb-8 max-w-[34rem] text-lg">
            They stand on the desk CaseControl was built at, so they are known to work. It is not limited to them. Point
            at one, or tap it, to see its light.
          </p>
          <ul className="flex flex-col gap-1">
            {TESTED_DEVICES.map((d) => (
              <li
                key={d.id}
                className="rounded-2xl hover:bg-row-hover/80 has-aria-pressed:has-[[aria-pressed=true]]:bg-chosen/90"
                onPointerEnter={(e) => e.pointerType === 'mouse' && onLook(d.id)}
                onPointerLeave={(e) => e.pointerType === 'mouse' && onLook(kept)}
              >
                <button
                  type="button"
                  aria-pressed={kept === d.id}
                  onClick={() => {
                    const next = kept === d.id ? null : d.id
                    setKept(next)
                    onLook(next)
                  }}
                  className="flex w-full cursor-pointer gap-4 rounded-2xl px-3 py-3 text-left"
                >
                  <span className="mt-0.5 text-text">
                    <DeviceIcon id={d.id} size={28} />
                  </span>
                  <span>
                    <span className="block text-lg leading-snug font-bold">{d.name}</span>
                    <span className="block text-muted">{d.what}</span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
          <h3 className="display mt-10 text-2xl">You have something else? Help to test it</h3>
          <p className="mt-3 max-w-[36rem]">
            The drivers come from{' '}
            <a className="text-text underline underline-offset-4" href="https://openrgb.org">
              OpenRGB
            </a>{' '}
            and also know more MSI boards with Mystic Light and more GeForce RTX cards. Nobody has tried those with
            CaseControl yet: maybe you are the first.
          </p>
          <p className="mt-3 max-w-[36rem]">
            Memory, coolers and other brands need a driver first. Open an issue for any RGB controller you have, whether
            it works or not. Every report and every test helps to connect more of them.
          </p>
          <a
            href={REPORT_DEVICE}
            className="mt-6 inline-flex h-12 items-center rounded-xl border border-border-strong bg-bg px-5 font-bold hover:bg-hover"
          >
            Report your device
          </a>
        </div>
      </div>
    </section>
  )
}

function Fact({ icon, title, children }: { icon: ReactNode; title: string; children: ReactNode }) {
  const ref = useSeen<HTMLLIElement>()
  return (
    <li ref={ref}>
      <span className="mb-5 grid size-24 place-content-center rounded-3xl bg-black text-white">{icon}</span>
      <h3 className="display text-2xl">{title}</h3>
      <p className="mt-2 text-ink-muted">{children}</p>
    </li>
  )
}

const PICTURES = [
  {
    file: 'panel',
    width: 744,
    height: 1322,
    alt: 'The CaseControl panel: three profiles, a colour disc, a brightness bar and five devices with their colours and switches.',
    text: 'Everything you need every day is in the first view.',
  },
  {
    file: 'leds',
    width: 744,
    height: 1027,
    alt: 'The view for single LEDs: a picture of the keyboard, each key in its own colour from orange to purple.',
    text: 'Down to a single key: click or drag to pick LEDs.',
  },
  {
    file: 'programs',
    width: 744,
    height: 1356,
    alt: 'The view of other lighting programs: which ones interfere, and one button that closes them all.',
    text: 'Which programs light the same devices, and one button to close them.',
  },
]

export function Facts() {
  return (
    <section id="app" className={`${WIDTH} py-24 lg:py-32`}>
      <h2 className="display max-w-[46rem] text-4xl sm:text-5xl">
        It is there for ten seconds, then it is out of the way
      </h2>
      <p className="mt-5 max-w-[42rem] text-lg text-ink-muted">
        CaseControl is a native Windows app that sets the colours of RGB hardware. It lives next to the clock: a click
        on its icon opens the panel, a click beside it closes it. There is no main window, and nothing to sign in to.
      </p>
      <ul className="mt-16 grid items-start gap-x-8 gap-y-14 md:grid-cols-3">
        {PICTURES.map((p) => (
          <li key={p.file}>
            <img
              src={`/app/${p.file}.webp`}
              alt={p.alt}
              width={p.width}
              height={p.height}
              loading="lazy"
              decoding="async"
              className="h-auto w-full max-w-[23.25rem] rounded-xl"
            />
            <p className="mt-4 text-ink-muted">{p.text}</p>
          </li>
        ))}
      </ul>
      <ul className="mt-24 grid gap-x-12 gap-y-14 sm:grid-cols-2 lg:grid-cols-4">
        <Fact icon={<StillIcon />} title="Idle means idle">
          While nothing moves, CaseControl uses no processor time. With sample devices and the panel closed, a wave over
          all five took 0.3% of one core.
        </Fact>
        <Fact icon={<SmallIcon />} title="Small and quick">
          One native program without a browser inside. A click on the icon has the panel open in about 11 ms.
        </Fact>
        <Fact icon={<KeepOutIcon />} title="Nothing extra">
          No ads, no telemetry, no account, no kernel driver. It runs without administrator rights.
        </Fact>
        <Fact icon={<PlugsIcon />} title="Good neighbour">
          It shows which lighting programs fight over the same devices, and closes them with one button. FanControl
          keeps running.
        </Fact>
      </ul>
    </section>
  )
}

export function HomeAssistant() {
  const ref = useSeen<HTMLSpanElement>()
  return (
    <section id="home-assistant" className="border-t border-line">
      <div className={`${WIDTH} grid gap-12 py-24 lg:grid-cols-2 lg:py-32`}>
        <div>
          <span ref={ref} className="mb-7 grid size-24 place-content-center rounded-3xl bg-black text-white">
            <HomeIcon />
          </span>
          <h2 className="display text-4xl sm:text-5xl">Your PC as a lamp in Home Assistant</h2>
          <p className="mt-5 max-w-[34rem] text-lg text-ink-muted">
            Movie on, lights down, and the PC joins in. Every device becomes a lamp, and Home Assistant sees when you
            change something in the panel. This is off by default.
          </p>
        </div>
        <div>
          <ol className="flex flex-col gap-8">
            {HOME_ASSISTANT_STEPS.map((s, i) => (
              <li key={s.title} className="grid grid-cols-[3.5rem_1fr]">
                <span aria-hidden="true" className="display text-4xl">
                  {i + 1}
                </span>
                <div>
                  <h3 className="display text-xl">{s.title}</h3>
                  <p className="mt-1.5 text-ink-muted">{s.text}</p>
                </div>
              </li>
            ))}
          </ol>
          <p className="mt-8 border-t border-line pt-6 text-ink-muted">
            The connection is not encrypted, so CaseControl only accepts brokers in your own network. It keeps the
            password readable in your settings file: give it a user of its own.
          </p>
        </div>
      </div>
    </section>
  )
}

export function Questions() {
  return (
    <section id="questions" className="border-t border-line">
      <div className={`${WIDTH} py-24 lg:py-32`}>
        <h2 className="display text-4xl sm:text-5xl">Before you install it</h2>
        <div className="mt-14 grid gap-x-16 gap-y-10 md:grid-cols-2">
          {QUESTIONS.map((q) => (
            <div key={q.question}>
              <h3 className="text-lg font-bold">{q.question}</h3>
              <p className="mt-1.5 max-w-[36rem] text-ink-muted">{q.answer}</p>
            </div>
          ))}
        </div>
      </div>
    </section>
  )
}

export function GetIt() {
  return (
    <section
      id="download"
      data-station="download"
      className="shade relative z-3 min-h-svh px-5 pt-28 sm:px-8 lg:flex lg:flex-col lg:justify-center lg:pt-0"
    >
      <h2 className="display max-w-[38rem] text-4xl sm:text-6xl">Set the light and get on with it</h2>
      <p className="mt-5 mb-8 max-w-[30rem] text-lg">
        The button leads to the newest version on GitHub. Take the file that ends in{' '}
        <span className="whitespace-nowrap">setup.exe</span>.
      </p>
      <div className="flex flex-wrap items-center gap-x-7 gap-y-4">
        <Download />
        <a href={SOURCE} className="underline underline-offset-4">
          Read the source code
        </a>
      </div>
    </section>
  )
}
