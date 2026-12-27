import { beforeEach, describe, expect, it } from 'vitest'
import { Show } from '../../src/lighting/application/show'
import { createLightStore, type LightStore } from '../../src/lighting/application/store'
import { discToRgb, parseHex, rgbToDisc, toHex } from '../../src/lighting/domain/colour'
import { DEVICES } from '../../src/lighting/domain/devices'
import { shownColour, shownEffect } from '../../src/lighting/domain/light'

let store: LightStore
const picture = (seconds = 0) => new Show().picture(store.get(), seconds, true)

beforeEach(() => {
  store = createLightStore('Evening', () => 0)
})

describe('the light of the devices', () => {
  it('has the five devices of the app, and a picture for every LED', () => {
    expect(DEVICES.map((d) => d.name)).toEqual(['Mainboard', 'Graphics card', 'Keyboard', 'Mouse', 'Speakers'])
    for (const d of DEVICES) expect(picture()[d.id]).toHaveLength(d.zones.reduce((n, z) => n + z.leds, 0))
  })

  it('a colour for everything reaches everything and ends the effect (FR-12)', () => {
    store.setEffect('wave')
    expect(shownEffect(store.get())).toBe('wave')
    store.setColour([255, 0, 0])
    expect(shownEffect(store.get())).toBeNull()
    expect(toHex(shownColour(store.get()) ?? [0, 0, 0])).toBe('#FF0000')
    expect(picture().keyboard.every((c) => toHex(c) === '#FF0000')).toBe(true)
  })

  it('a colour for one device leaves the others alone (FR-13)', () => {
    store.setColour([255, 0, 0])
    store.choose('mouse')
    store.setColour([0, 0, 255])
    expect(toHex(picture().mouse[0] ?? [1, 1, 1])).toBe('#0000FF')
    expect(toHex(picture().keyboard[0] ?? [1, 1, 1])).toBe('#FF0000')
    store.choose('everything')
    expect(shownColour(store.get())).toBeNull()
  })

  it('brightness multiplies, a switch turns off and keeps the colour (FR-13)', () => {
    store.setColour([200, 100, 0])
    store.setBrightness(50)
    expect(picture().keyboard[0]).toEqual([100, 50, 0])
    store.choose('keyboard')
    store.setBrightness(50)
    expect(picture().keyboard[0]).toEqual([50, 25, 0])
    store.setOn('keyboard', false)
    expect(picture().keyboard[0]).toEqual([0, 0, 0])
    store.setOn('keyboard', true)
    expect(picture().keyboard[0]).toEqual([50, 25, 0])
    store.setOn('everything', false)
    expect(
      Object.values(picture())
        .flat()
        .flat()
        .every((v) => v === 0),
    ).toBe(true)
  })

  it('the graphics card is white only (FR-16)', () => {
    store.setColour([255, 0, 0])
    const [led] = picture().gpu
    expect(new Set(led).size).toBe(1)
    expect(led?.[0]).toBeGreaterThan(0)
  })

  it('undo takes back one change after the other, a drag as one (FR-14)', () => {
    const before = store.get()
    expect(store.canUndo()).toBe(false)
    store.setColour([255, 0, 0])
    for (let v = 99; v > 40; v--) store.setBrightness(v)
    store.undo()
    expect(store.get().brightness).toBe(100)
    expect(shownColour(store.get())).toEqual([255, 0, 0])
    store.undo()
    expect(store.get().devices).toEqual(before.devices)
    expect(store.canUndo()).toBe(false)
  })

  it('stands still when nothing may move (FR-21)', () => {
    store.setEffect('wave')
    const show = new Show()
    expect(show.picture(store.get(), 3, false)).toEqual(show.picture(store.get(), 99, false))
    expect(show.picture(store.get(), 3, true)).not.toEqual(show.picture(store.get(), 5, true))
  })
})

describe('colours', () => {
  it('reads what people type', () => {
    expect(parseHex('#ff6000')).toEqual([255, 96, 0])
    expect(parseHex(' F60 ')).toEqual([255, 102, 0])
    expect(parseHex('orange')).toBeNull()
  })

  it('finds a colour of the disc again', () => {
    for (const c of [
      [255, 0, 0],
      [0, 255, 0],
      [255, 96, 0],
      [255, 255, 255],
    ] as const) {
      const { hue, saturation } = rgbToDisc(c)
      expect(toHex(discToRgb(hue, saturation))).toBe(toHex(c))
    }
  })
})
