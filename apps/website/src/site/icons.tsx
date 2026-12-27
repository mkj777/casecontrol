// Icons drawn for this page. Lines take the colour of the text; what shines in them (`lamp`) takes the colours of the
// chosen light. How they move is in icons.css.
import type { ReactNode } from 'react'
import type { DeviceId } from '../lighting/domain/devices'
import type { EffectKind } from '../lighting/domain/effect'

function Icon({
  name,
  size = 24,
  box = 24,
  children,
}: {
  name: string
  size?: number
  box?: number
  children: ReactNode
}) {
  return (
    <svg
      className={`icon i-${name}`}
      width={size}
      height={size}
      viewBox={`0 0 ${box} ${box}`}
      fill="none"
      stroke="currentColor"
      strokeWidth={box === 48 ? 2.4 : 1.7}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {children}
    </svg>
  )
}

/** The app's icon: a fan in a ring of light. */
export function Logo({ size = 28 }: { size?: number }) {
  const blade = 'M22.6 20.2c-1.4-5.6 1.4-9.4 6-9.8-1.9 3.2-2.3 7-.4 9.8z'
  return (
    <svg className="icon i-logo" width={size} height={size} viewBox="0 0 48 48" aria-hidden="true">
      <circle className="lamp-a" cx="24" cy="24" r="19.5" fill="none" strokeWidth="3.6" />
      <g className="turns" fill="currentColor">
        {[0, 120, 240].map((a) => (
          <path key={a} d={blade} transform={`rotate(${a} 24 24)`} />
        ))}
      </g>
      <circle cx="24" cy="24" r="3" fill="currentColor" />
    </svg>
  )
}

const EFFECT_SHAPES: Record<EffectKind, ReactNode> = {
  breathing: (
    <>
      <circle className="lamp-a breath" cx="24" cy="24" r="15" />
      <circle className="fill-a breath-in" cx="24" cy="24" r="7" />
    </>
  ),
  heartbeat: (
    <>
      <path opacity=".25" d="M5 25h9l4-12 6 22 5-15 3 5h11" />
      <path className="lamp-a beat" pathLength="100" d="M5 25h9l4-12 6 22 5-15 3 5h11" />
    </>
  ),
  cycle: (
    <>
      <circle opacity=".25" cx="24" cy="24" r="14" />
      <g className="turns">
        <circle className="fill-a" cx="24" cy="10" r="4.2" />
        <circle className="fill-b" cx="36.1" cy="31" r="4.2" />
        <circle className="fill-c" cx="11.9" cy="31" r="4.2" />
      </g>
    </>
  ),
  wave: (
    <>
      {[8, 16, 24, 32, 40].map((x, i) => (
        <path
          key={x}
          className={`bar ${['lamp-a', 'lamp-b', 'lamp-c', 'lamp-b', 'lamp-a'][i]}`}
          style={{ animationDelay: `${i * -0.24}s` }}
          d={`M${x} 14v20`}
        />
      ))}
    </>
  ),
  drift: (
    <>
      <path className="lamp-a slide" d="M6 14h16M30 14h5" />
      <path className="lamp-b slide late" d="M12 24h7M27 24h15" />
      <path className="lamp-c slide" d="M6 34h10M24 34h13" />
    </>
  ),
  aurora: (
    <>
      <path className="lamp-a veil" d="M9 38c0-12 7-14 5-28" />
      <path className="lamp-b veil late" d="M20 38c0-12 8-15 5-30" />
      <path className="lamp-c veil later" d="M32 38c0-11 7-13 5-26" />
    </>
  ),
  ocean: (
    // the waves pass behind a window, so that they never leave the place of the icon
    <svg x="5" width="38" height="48" viewBox="5 0 38 48" overflow="hidden">
      <title>Ocean</title>
      <path className="lamp-a swell" d="M-8 20c4-6 8-6 12 0s8 6 12 0 8-6 12 0 8 6 12 0 8-6 12 0 8 6 12 0 8-6 12 0" />
      <path
        className="lamp-b swell late"
        d="M-8 31c4-6 8-6 12 0s8 6 12 0 8-6 12 0 8 6 12 0 8-6 12 0 8 6 12 0 8-6 12 0"
      />
    </svg>
  ),
  twinkle: (
    <>
      {[
        [12, 13, 5],
        [33, 10, 3.5],
        [25, 25, 6],
        [11, 34, 3.5],
        [37, 35, 5],
      ].map(([x = 0, y = 0, r = 0], i) => (
        <path
          key={x}
          className={`star ${['lamp-a', 'lamp-b', 'lamp-c'][i % 3]}`}
          style={{ animationDelay: `${i * -0.7}s`, transformOrigin: `${x}px ${y}px` }}
          d={`M${x} ${y - r}v${2 * r}M${x - r} ${y}h${2 * r}`}
        />
      ))}
    </>
  ),
  comet: (
    <>
      <circle opacity=".25" cx="24" cy="24" r="14" />
      <g className="turns">
        <path className="lamp-a" d="M10 24a14 14 0 0 1 14-14" />
        <circle className="fill-a" cx="24" cy="10" r="4.2" />
      </g>
    </>
  ),
  scanner: (
    <>
      <path opacity=".25" d="M6 24h36" />
      <path d="M6 15v18M42 15v18" />
      <path className="lamp-a scan" d="M24 15v18" />
    </>
  ),
  ripple: (
    <>
      <circle className="fill-a" cx="24" cy="24" r="3" />
      <circle className="lamp-a ring" cx="24" cy="24" r="9" />
      <circle className="lamp-b ring late" cx="24" cy="24" r="17" />
    </>
  ),
  fire: (
    <>
      <path
        className="lamp-a flame"
        d="M24 6c3 8 12 12 12 22a12 12 0 0 1-24 1c0-6 4-8 5-13 3 2 4 4 4 7 3-4 4-10 3-17z"
      />
      <path className="lamp-b flame late" d="M24 28c2 3 4 4 4 7a4 4 0 0 1-8 0c0-3 2-4 4-7z" />
    </>
  ),
}

export const EffectIcon = ({ kind, size = 48 }: { kind: EffectKind; size?: number }) => (
  <Icon name={kind} size={size} box={48}>
    {EFFECT_SHAPES[kind]}
  </Icon>
)

const DEVICE_SHAPES: Record<DeviceId | 'everything', ReactNode> = {
  everything: (
    <>
      <rect x="3.5" y="3.5" width="7" height="7" rx="1.5" />
      <rect x="13.5" y="3.5" width="7" height="7" rx="1.5" />
      <rect x="3.5" y="13.5" width="7" height="7" rx="1.5" />
      <rect x="13.5" y="13.5" width="7" height="7" rx="1.5" />
    </>
  ),
  mainboard: (
    <>
      <rect x="3.5" y="3.5" width="17" height="17" rx="2.5" />
      <rect x="7" y="7" width="6" height="6" rx="1" />
      <path d="M16.5 7v6M7 16.8h9.5" />
    </>
  ),
  gpu: (
    <>
      <path d="M3 4.5v15M3 7h16.5a1.5 1.5 0 0 1 1.5 1.5v7a1.5 1.5 0 0 1-1.5 1.5H3" />
      <circle cx="8.8" cy="12" r="2.4" />
      <circle cx="15.8" cy="12" r="2.4" />
    </>
  ),
  keyboard: (
    <>
      <rect x="2.5" y="6" width="19" height="12" rx="2.5" />
      <path d="M6.5 10h.01M10 10h.01M14 10h.01M17.5 10h.01M8 14h8" />
    </>
  ),
  mouse: (
    <>
      <rect x="6.5" y="3" width="11" height="18" rx="5.5" />
      <path d="M12 7v3.5" />
    </>
  ),
  speakers: (
    <>
      <rect x="5.5" y="3" width="13" height="18" rx="3.5" />
      <circle cx="12" cy="14.5" r="3.3" />
      <path d="M12 7.2h.01" />
    </>
  ),
}

export const DeviceIcon = ({ id, size = 20 }: { id: DeviceId | 'everything'; size?: number }) => (
  <Icon name="device" size={size}>
    {DEVICE_SHAPES[id]}
  </Icon>
)

export const DownloadIcon = () => (
  <Icon name="download" size={22}>
    <path className="drop" d="M12 4v10.5M7.5 10.5l4.5 4.3 4.5-4.3" />
    <path d="M4 16.5v1.8A1.7 1.7 0 0 0 5.7 20h12.6a1.7 1.7 0 0 0 1.7-1.7v-1.8" />
  </Icon>
)
export const UndoIcon = () => (
  <Icon name="undo" size={18}>
    <path d="M8 5 3.8 9.2 8 13.5M4.2 9.2H14a5.5 5.5 0 0 1 0 11h-3.5" />
  </Icon>
)
export const SunIcon = () => (
  <Icon name="sun" size={20}>
    <circle cx="12" cy="12" r="4" />
    <path d="M12 2.8v2M12 19.2v2M2.8 12h2M19.2 12h2M5.5 5.5l1.4 1.4M17.1 17.1l1.4 1.4M5.5 18.5l1.4-1.4M17.1 6.9l1.4-1.4" />
  </Icon>
)
export const DownIcon = () => (
  <Icon name="down" size={16}>
    <path d="m6 9.5 6 6 6-6" />
  </Icon>
)
export const CheckIcon = () => (
  <Icon name="check" size={16}>
    <path d="m5 12.5 4.5 4.5L19 7.5" />
  </Icon>
)

/** Large ones for what CaseControl is like. */
export const StillIcon = () => (
  <Icon name="still" size={56} box={48}>
    <path opacity=".3" d="M4 24h40" />
    <path className="lamp-a pulse" pathLength="100" d="M4 24h12l4-11 7 22 4-11h13" />
  </Icon>
)
export const SmallIcon = () => (
  <Icon name="small" size={56} box={48}>
    <rect x="5" y="8" width="38" height="28" rx="4" />
    <path d="M5 30h38" />
    <rect className="lamp-a pops" x="27" y="14" width="11" height="12" rx="2" />
    <path d="M18 42h12" />
  </Icon>
)
export const KeepOutIcon = () => (
  <Icon name="keepout" size={56} box={48}>
    <path d="M24 5 40 11v12c0 10-7 17-16 20C15 40 8 33 8 23V11z" />
    <path className="lamp-a draws" pathLength="100" d="m16.5 24 5.5 5.5 10-11" />
  </Icon>
)
export const PlugsIcon = () => (
  <Icon name="plugs" size={56} box={48}>
    <g className="left">
      <path d="M4 24h8M12 15h7v18h-7zM19 20h5M19 28h5" />
    </g>
    <g className="right">
      <path d="M44 24h-8M36 15h-7v18h7z" />
      <path className="lamp-a" d="M29 20h-1M29 28h-1" />
    </g>
  </Icon>
)
export const HomeIcon = () => (
  <Icon name="home" size={56} box={48}>
    <path d="M6 23 24 7l18 16M11 19v21h26V19" />
    <path className="lamp-a bulb" d="M24 22a6 6 0 0 1 3.5 10.8V35h-7v-2.2A6 6 0 0 1 24 22z" />
    <path className="lamp-b rays" d="M24 15.5v2M14.8 28h1.5M31.7 28h1.5" />
  </Icon>
)
