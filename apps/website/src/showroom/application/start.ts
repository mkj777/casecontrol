// Whether this device gets the 3D desk at all, before anything of it is loaded.

export interface Abilities {
  /** `?desk=always`: also where it is slow, for tests and pictures. */
  readonly always: boolean
  readonly offscreen: boolean
  readonly savesData: boolean
}

export const canShow = ({ always, offscreen, savesData }: Abilities) => offscreen && (always || !savesData)
