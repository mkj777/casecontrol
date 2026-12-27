import { Radio } from '@base-ui/react/radio'
import { RadioGroup } from '@base-ui/react/radio-group'
import { EffectIcon } from '../../site/icons'
import { EFFECTS, type EffectKind } from '../domain/effect'
import { shownEffect } from '../domain/light'
import { light, useLight } from './light'

/** All effects to try. They run on everything here, as they do in the app with "Everything" chosen. */
export function EffectList() {
  // what everything shows, whatever is chosen in the panel: a click here reaches everything
  const chosen = shownEffect({ ...useLight(), chosen: 'everything' })
  return (
    <RadioGroup
      aria-label="Effects"
      value={chosen ?? ''}
      onValueChange={(kind) => {
        light.choose('everything')
        light.setEffect(kind as EffectKind)
      }}
      className="grid gap-x-3 sm:grid-cols-2"
    >
      {EFFECTS.map((e) => (
        <Radio.Root
          key={e.kind}
          value={e.kind}
          className="flex cursor-pointer items-center gap-4 rounded-2xl px-3 py-2.5 hover:bg-row-hover/80 data-checked:bg-chosen/90"
        >
          <EffectIcon kind={e.kind} />
          <span>
            <span className="display block text-xl">{e.name}</span>
            <span className="block text-[0.95rem] text-muted">{e.says}</span>
          </span>
        </Radio.Root>
      ))}
    </RadioGroup>
  )
}
