// The panel of the app, for trying: the same controls in the same places (docs/design-system.md, "First view").
import { Radio } from '@base-ui/react/radio'
import { RadioGroup } from '@base-ui/react/radio-group'
import { Select } from '@base-ui/react/select'
import { Slider } from '@base-ui/react/slider'
import { Switch } from '@base-ui/react/switch'
import { type ReactNode, useEffect, useRef, useState } from 'react'
import { CheckIcon, DeviceIcon, DownIcon, SunIcon, UndoIcon } from '../../site/icons'
import type { Show } from '../application/show'
import { parseHex, type Rgb, toHex } from '../domain/colour'
import { DEVICES, type DeviceId } from '../domain/devices'
import { EFFECTS, type EffectKind, PALETTES } from '../domain/effect'
import * as domain from '../domain/light'
import { Disc } from './disc'
import { light, useLight, useShow } from './light'

/** The black one is "Off": it turns the light off and keeps the colours. */
const QUICK: readonly (readonly { name: string; colour: Rgb }[])[] = [
  [
    { name: 'White', colour: [255, 255, 255] },
    { name: 'Green', colour: [0, 255, 0] },
    { name: 'Cyan', colour: [0, 255, 255] },
    { name: 'Blue', colour: [0, 0, 255] },
    { name: 'Purple', colour: [128, 0, 255] },
  ],
  [
    { name: 'Off', colour: [0, 0, 0] },
    { name: 'Yellow', colour: [255, 200, 0] },
    { name: 'Orange', colour: [255, 96, 0] },
    { name: 'Red', colour: [255, 0, 0] },
    { name: 'Magenta', colour: [255, 0, 255] },
  ],
]

const gradient = (all: readonly Rgb[]) =>
  `linear-gradient(90deg, ${(all.length > 1 ? all : [all[0], all[0]]).map((c) => toHex(c ?? [0, 0, 0])).join(', ')})`

export function Panel({ id }: { id: string }) {
  const now = useLight()
  const effect = domain.shownEffect(now)
  const setting = domain.shownSetting(now)
  const colour = domain.shownColour(now)
  const white = domain.isWhiteOnly(now.chosen)
  const brightness = domain.shownBrightness(now)
  const name = DEVICES.find((d) => d.id === now.chosen)?.name ?? 'Everything'
  // white lamps are not offered what only changes the colour, unless they show it already
  const offered = EFFECTS.filter((e) => !white || e.kind === effect || (e.kind !== 'cycle' && e.kind !== 'wave'))

  return (
    <section
      id={id}
      aria-label="CaseControl panel"
      className="panel flex w-full flex-col gap-3 rounded-xl border border-border-strong bg-bg px-4 py-3.5 text-sm text-text"
    >
      {/* biome-ignore lint/a11y/useSemanticElements: a fieldset would need a legend that repeats this */}
      <div role="group" aria-label="Profiles" className="grid grid-cols-3 gap-2">
        {domain.PROFILES.map((p) => (
          <button
            key={p.name}
            type="button"
            aria-pressed={now.profile === p.name}
            onClick={() => light.applyProfile(p.name)}
            className="group rounded-md text-xs text-muted aria-pressed:text-text"
          >
            <span
              className="mb-1.5 block h-7 rounded-md outline-2 outline-offset-2 outline-transparent group-aria-pressed:outline-text"
              style={{ background: gradient(p.tile) }}
            />
            {p.name}
          </button>
        ))}
      </div>

      <div className="flex items-center gap-2">
        <p className="mr-auto truncate text-base font-bold">{name}</p>
        <button
          type="button"
          aria-label="Undo"
          disabled={!light.canUndo()}
          onClick={light.undo}
          className="grid size-8 place-content-center rounded-md text-muted hover:bg-hover disabled:pointer-events-none disabled:opacity-0"
        >
          <UndoIcon />
        </button>
        <Choice
          label="Effect"
          value={effect === undefined ? 'mixed' : (effect ?? 'solid')}
          items={[
            ...(effect === undefined ? [{ value: 'mixed', label: 'Mixed' }] : []),
            { value: 'solid', label: 'Solid' },
            ...offered.map((e) => ({ value: e.kind, label: e.name })),
          ]}
          onChange={(value) => {
            if (value === 'solid') light.setColour(domain.colours(now.devices[first(now)].look)[0] ?? [255, 255, 255])
            else if (value !== 'mixed') light.setEffect(value as EffectKind)
          }}
        />
        <Hex colour={colour} disabled={white} />
      </div>

      <div className="flex items-center justify-between">
        <Quick colours={QUICK[0] ?? []} disabled={white} />
        <Disc colour={colour ?? domain.meanColour(now)} marked={!effect} disabled={white} />
        <Quick colours={QUICK[1] ?? []} disabled={white} />
      </div>

      {setting && !white && (
        <div className="grid grid-cols-[1fr_auto_1fr] items-center gap-x-3">
          <Choice
            label="Palette"
            wide
            value={PALETTES.find((p) => p.colours.every((c, i) => c === setting.colours[i]))?.name ?? 'own'}
            items={[
              ...PALETTES.map((p) => ({ value: p.name, label: p.name, colours: p.colours })),
              { value: 'own', label: 'Own colours', colours: setting.colours },
            ]}
            onChange={(value) => {
              const found = PALETTES.find((p) => p.name === value)
              if (found) light.setSetting({ colours: found.colours })
            }}
          />
          <span aria-hidden="true">Speed</span>
          <Slider.Root
            value={setting.speed}
            onValueChange={(v) => light.setSetting({ speed: v as number })}
            onValueCommitted={() => light.endDrag()}
          >
            <Slider.Control className="flex h-6 cursor-pointer touch-none items-center">
              <Slider.Track className="h-1 w-full rounded-full bg-disabled">
                <Slider.Indicator className="rounded-full bg-text" />
                <Slider.Thumb
                  aria-label="Speed"
                  className="thumb size-4 rounded-full bg-text outline-offset-2 outline-text has-[:focus-visible]:outline-2"
                />
              </Slider.Track>
            </Slider.Control>
          </Slider.Root>
        </div>
      )}

      <Slider.Root
        value={brightness}
        onValueChange={(v) => light.setBrightness(v as number)}
        onValueCommitted={() => light.endDrag()}
        thumbAlignment="edge-client-only"
      >
        <Slider.Control className="relative h-10 cursor-pointer touch-none overflow-hidden rounded-lg bg-border outline-offset-2 outline-text has-[:focus-visible]:outline-2">
          <Slider.Track className="size-full">
            <Slider.Indicator className="bg-text" />
            <Slider.Thumb aria-label="Brightness" className="thumb thumb-bar h-full w-2" />
          </Slider.Track>
          <span className="pointer-events-none absolute inset-0 flex items-center justify-between px-3">
            <span className={brightness > 9 ? 'text-bg' : 'text-text'}>
              <SunIcon />
            </span>
            <span className={`tabular-nums ${brightness > 94 ? 'text-bg' : 'text-text'}`}>{brightness}</span>
          </span>
        </Slider.Control>
      </Slider.Root>

      <RadioGroup
        aria-label="Devices"
        value={now.chosen}
        onValueChange={(v) => light.choose(v as domain.Choice)}
        className="-mx-2 flex flex-col"
      >
        <Row id="everything" name="Everything" now={now} />
        {DEVICES.map((d) => (
          <Row key={d.id} id={d.id} name={d.name} now={now}>
            <Band id={d.id} />
          </Row>
        ))}
      </RadioGroup>
    </section>
  )
}

const first = (now: domain.Light): DeviceId => (now.chosen === 'everything' ? 'mainboard' : now.chosen)

function Row({
  id,
  name,
  now,
  children,
}: {
  id: domain.Choice
  name: string
  now: domain.Light
  children?: ReactNode
}) {
  return (
    <div className="relative flex h-[33px] items-center gap-3 rounded-md px-2 has-[[role=radio][data-checked]]:bg-chosen hover:bg-row-hover">
      <Radio.Root value={id} className="flex h-full grow cursor-pointer items-center gap-2.5 rounded-md">
        <span className="text-muted">
          <DeviceIcon id={id} />
        </span>
        {name}
      </Radio.Root>
      {children}
      <Switch.Root
        checked={domain.isOn(now, id)}
        onCheckedChange={(on) => light.setOn(id, on)}
        aria-label={name}
        className="flex h-5 w-9 shrink-0 items-center cursor-pointer rounded-full border border-disabled data-checked:border-text data-checked:bg-text"
      >
        <Switch.Thumb className="block size-3 translate-x-[3px] rounded-full bg-muted data-checked:translate-x-[18px] data-checked:bg-bg" />
      </Switch.Root>
    </div>
  )
}

/** What the device shows right now. */
function Band({ id }: { id: DeviceId }) {
  const ref = useRef<HTMLSpanElement>(null)
  const draw = useRef((show: Show, now: domain.Light, time: number, moving: boolean) => {
    const leds = show.picture(now, time, moving)[id]
    const few = Array.from({ length: Math.min(12, leds.length) }, (_, i) => leds[Math.floor((i * leds.length) / 12)])
    const all = (leds.length > 12 ? few : leds).map((c) => c ?? ([0, 0, 0] as const))
    if (ref.current) ref.current.style.background = gradient(all)
  }).current
  useShow(ref, draw)
  return <span ref={ref} aria-hidden="true" className="h-2.5 w-24 rounded-xs outline outline-border-strong" />
}

function Quick({ colours, disabled }: { colours: readonly { name: string; colour: Rgb }[]; disabled: boolean }) {
  return (
    <div className="flex flex-col gap-1.5">
      {colours.map(({ name, colour }) => (
        <button
          key={name}
          type="button"
          aria-label={name}
          disabled={disabled}
          onClick={() => (name === 'Off' ? light.setOn(light.get().chosen, false) : light.setColour(colour))}
          className="group grid size-6 place-content-center rounded-full disabled:opacity-25"
        >
          <span
            className="block size-[18px] rounded-full outline outline-disabled/60 transition-transform group-hover:scale-125"
            style={{ background: toHex(colour) }}
          />
        </button>
      ))}
    </div>
  )
}

function Hex({ colour, disabled }: { colour: Rgb | null; disabled: boolean }) {
  const shown = colour ? toHex(colour) : ''
  const [text, setText] = useState(shown)
  useEffect(() => setText(shown), [shown])
  function take() {
    const typed = parseHex(text)
    // black is "Off", as the quick colour: the colours stay
    if (typed?.every((v) => v === 0)) {
      light.setOn(light.get().chosen, false)
      setText(shown)
    } else if (typed && toHex(typed) !== shown) light.setColour(typed)
    else setText(shown)
  }
  return (
    <input
      aria-label="Hex"
      value={text}
      placeholder="Mixed"
      disabled={disabled}
      spellCheck={false}
      autoComplete="off"
      maxLength={9}
      onChange={(e) => setText(e.target.value)}
      onBlur={take}
      onKeyDown={(e) => e.key === 'Enter' && take()}
      className="h-8 w-20 rounded-md bg-raised px-2 font-mono text-[13px] placeholder:text-faint disabled:opacity-40"
    />
  )
}

interface Item {
  value: string
  label: string
  colours?: readonly Rgb[]
}

function Choice(p: { label: string; value: string; items: Item[]; wide?: boolean; onChange: (value: string) => void }) {
  return (
    <Select.Root value={p.value} items={p.items} onValueChange={(v) => v && p.onChange(v)} modal={false}>
      <Select.Trigger
        aria-label={p.label}
        className={`flex h-8 cursor-pointer items-center justify-between gap-1.5 rounded-md bg-raised pr-2 pl-3 whitespace-nowrap hover:bg-hover ${p.wide ? 'w-full' : ''}`}
      >
        <Select.Value />
        <span className="text-muted">
          <DownIcon />
        </span>
      </Select.Trigger>
      <Select.Portal>
        <Select.Positioner className="z-50" sideOffset={4} alignItemWithTrigger={false}>
          <Select.Popup className="max-h-(--available-height) min-w-44 overflow-y-auto rounded-lg border border-border-strong bg-surface p-1 text-sm text-text shadow-2xl">
            {p.items.map((item) => (
              <Select.Item
                key={item.value}
                value={item.value}
                className="flex h-8 cursor-pointer items-center gap-2.5 rounded-md px-2.5 outline-none data-highlighted:bg-hover"
              >
                {item.colours && (
                  <span className="h-2.5 w-9 rounded-xs" style={{ background: gradient(item.colours) }} />
                )}
                <Select.ItemText className="mr-auto">{item.label}</Select.ItemText>
                <Select.ItemIndicator>
                  <CheckIcon />
                </Select.ItemIndicator>
              </Select.Item>
            ))}
          </Select.Popup>
        </Select.Positioner>
      </Select.Portal>
    </Select.Root>
  )
}
