// FR-17: the website calculates the same light as the app. effects.json comes from the app's own code:
// cargo run -p cc-core --example effect_samples > apps/website/tests/unit/effects.json
import { describe, expect, it } from 'vitest'
import { toHex } from '../../src/lighting/domain/colour'
import { EFFECTS, type EffectKind, PALETTES, Play, places, startEffect } from '../../src/lighting/domain/effect'
import samples from './effects.json'

const zones = [
  { kind: 'linear', leds: 12 },
  { kind: 'single', leds: 1 },
] as const

describe('effects', () => {
  it('are the twelve of the app, by name and in order (FR-3)', () => {
    expect(EFFECTS.map((e) => e.name)).toEqual([
      'Breathing',
      'Heartbeat',
      'Colour cycle',
      'Wave',
      'Colour drift',
      'Aurora',
      'Ocean',
      'Twinkle',
      'Comet',
      'Scanner',
      'Ripple',
      'Fire',
    ])
    expect(PALETTES.map((p) => p.name)).toEqual(samples.palettes)
  })

  it.each(samples.effects)('$kind looks as in the app', ({ kind, speed, pictures, still }) => {
    const effect = {
      ...startEffect(kind as EffectKind, [
        [255, 0, 0],
        [0, 0, 255],
      ]),
      speed,
    }
    const play = new Play(effect, places(samples.device, zones, [0, 1]))
    for (const { seconds, leds } of pictures) {
      const ours = play.colours(seconds * play.rate, 1)
      for (const [i, led] of leds.entries()) {
        const theirs = [1, 3, 5].map((at) => Number.parseInt(led.slice(at, at + 2), 16))
        // the last bit may differ: one side rounds in f32
        for (const c of [0, 1, 2]) expect(Math.abs((ours[i]?.[c] ?? -9) - (theirs[c] ?? 0))).toBeLessThanOrEqual(1)
      }
    }
    expect(play.still(1).map(toHex)).toEqual(still)
  })
})
