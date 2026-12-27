import type { Rgb } from '../domain/colour'
import type { Effect, EffectKind } from '../domain/effect'
import type { Choice, Light } from '../domain/light'
import * as domain from '../domain/light'

export type LightStore = ReturnType<typeof createLightStore>

/** Seconds on a clock that the page and its workers share. */
export const clock = () => (performance.timeOrigin + performance.now()) / 1000

/** Holds the light and what led to it. The panel, the brand and the desk listen to the same one. */
export function createLightStore(start = 'Evening', now: () => number = clock) {
  // a fixed moment, so that the server and the browser begin with the same
  let light = domain.profileLight(start, 0)
  let past: { light: Light; kind: string }[] = []
  const listeners = new Set<() => void>()

  function show(next: Light) {
    light = next
    for (const l of listeners) l()
  }
  /** Changes of one kind in a row, as in a drag, are one step back. */
  function change(kind: string, next: Light, oneOfMany = false) {
    if (!oneOfMany || past.at(-1)?.kind !== kind) past = [...past, { light, kind }].slice(-50)
    show(next)
  }

  return {
    get: () => light,
    subscribe(listener: () => void) {
      listeners.add(listener)
      return () => void listeners.delete(listener)
    },
    canUndo: () => past.length > 0,
    undo() {
      const last = past.at(-1)
      if (!last) return
      past = past.slice(0, -1)
      show({ ...last.light, chosen: light.chosen })
    },
    /** What comes next is a step of its own. */
    endDrag() {
      const last = past.at(-1)
      if (last) last.kind = ''
    },
    choose: (chosen: Choice) => show({ ...light, chosen }),
    applyProfile: (name: string) => change('', domain.profileLight(name, now(), light.chosen)),
    setColour: (colour: Rgb, dragging = false) =>
      change(`colour ${light.chosen}`, domain.withColour(light, colour), dragging),
    setEffect: (kind: EffectKind) => change('', domain.withEffect(light, kind, now())),
    setSetting: (setting: Partial<Pick<Effect, 'speed' | 'colours'>>) =>
      change(
        'speed' in setting ? `speed ${light.chosen}` : '',
        domain.withSetting(light, setting, now()),
        'speed' in setting,
      ),
    setBrightness: (value: number) => change(`brightness ${light.chosen}`, domain.withBrightness(light, value), true),
    setOn: (choice: Choice, on: boolean) => change('', domain.withOn(light, choice, on)),
  }
}
