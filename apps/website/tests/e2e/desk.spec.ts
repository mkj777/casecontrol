import { expect, type Page, test } from '@playwright/test'

// ?desk=always shows the 3D desk also where it would be too slow, as on a computer without a graphics card
const desk = (page: Page) => page.locator('[data-desk]')
const state = (page: Page, value: string | RegExp) =>
  expect(desk(page)).toHaveAttribute('data-desk', value, { timeout: 30_000 })

test('it runs, and it is only decoration (FR-20, FR-24)', async ({ page }) => {
  await page.goto('/?desk=always')
  await state(page, 'running')
  await expect(desk(page)).toHaveAttribute('aria-hidden', 'true')
  await expect(desk(page)).toHaveCSS('pointer-events', 'none')
  expect(page.workers()).toHaveLength(1)
})

test('it stops while the page covers it, and goes on (FR-23)', async ({ page }) => {
  await page.goto('/?desk=always')
  await state(page, 'running')
  await page.locator('#questions').scrollIntoViewIfNeeded()
  await page.locator('#questions').evaluate((e) => e.scrollIntoView({ behavior: 'instant' }))
  await state(page, 'paused')
  await page.evaluate(() => scrollTo({ top: 0, behavior: 'instant' }))
  await state(page, 'running')
})

test('it shows the chosen colour (FR-11, FR-12)', async ({ page, isMobile }) => {
  test.skip(isMobile, 'the panel covers the desk there')
  await page.goto('/?desk=always')
  await state(page, 'running')
  const light = async () => {
    const png = await page.locator('[data-desk] canvas').screenshot()
    return page.evaluate(async (data) => {
      // not with fetch: the site's security policy allows no data: addresses there
      const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
      const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/png' }))
      const c = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d')
      c?.drawImage(bitmap, 0, 0)
      // left of the panel and below the brand
      const d = c?.getImageData(0, bitmap.height * 0.4, bitmap.width * 0.65, bitmap.height * 0.5).data ?? []
      const sum = [0, 0, 0]
      for (let i = 0; i < d.length; i += 4) for (const k of [0, 1, 2]) sum[k] = (sum[k] ?? 0) + (d[i + k] ?? 0)
      return sum
    }, png.toString('base64'))
  }
  const panel = page.getByRole('region', { name: 'CaseControl panel' })
  await panel.getByRole('button', { name: 'Red' }).click()
  await expect
    .poll(
      async () => {
        const [r = 0, , b = 0] = await light()
        return r / (b + 1)
      },
      { timeout: 30_000 },
    )
    .toBeGreaterThan(1.3)
  await panel.getByRole('button', { name: 'Blue' }).click()
  await expect
    .poll(
      async () => {
        const [r = 0, , b = 0] = await light()
        return b / (r + 1)
      },
      { timeout: 30_000 },
    )
    .toBeGreaterThan(1.3)
})

/** The share of the pixels that are clearly different. Graphics cards round the edges of text a little differently. */
async function changed(page: Page, before: Buffer, after: Buffer) {
  return page.evaluate(
    async (pictures) => {
      const [a, b] = await Promise.all(
        pictures.map(async (data) => {
          const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
          const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/png' }))
          const c = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d')
          c?.drawImage(bitmap, 0, 0)
          return c?.getImageData(0, 0, bitmap.width, bitmap.height).data ?? new Uint8ClampedArray()
        }),
      )
      if (!a?.length || a.length !== b?.length) return 1
      let count = 0
      for (let i = 0; i < a.length; i += 4)
        if ([0, 1, 2].some((k) => Math.abs((a[i + k] ?? 0) - (b[i + k] ?? 0)) > 8)) count++
      return count / (a.length / 4)
    },
    [before.toString('base64'), after.toString('base64')],
  )
}

test('with reduced motion it stands still (FR-21)', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await page.goto('/?desk=always')
  await state(page, 'still')
  const pair = async () => {
    const one = await page.screenshot()
    await page.waitForTimeout(700)
    return changed(page, one, await page.screenshot())
  }
  expect(await pair()).toBeLessThan(0.001)
  // and the comparison does notice when something moves
  await page.emulateMedia({ reducedMotion: 'no-preference' })
  await state(page, 'running')
  await expect.poll(pair, { timeout: 15_000 }).toBeGreaterThan(0.01)
})

test('without WebGL a picture takes its place (FR-22)', async ({ page }) => {
  await page.addInitScript(() => {
    // this browser has none
    delete (window as { OffscreenCanvas?: unknown }).OffscreenCanvas
  })
  await page.goto('/')
  await state(page, 'picture')
  const img = desk(page).locator('img')
  await expect(img).toBeVisible()
  expect(await img.evaluate((i: HTMLImageElement) => i.decode().then(() => i.naturalWidth))).toBeGreaterThan(0)
  expect(page.workers()).toHaveLength(0)
})

test('no error, and no other server is asked (NFR-5, NFR-6)', async ({ page, baseURL, context }) => {
  const errors: string[] = []
  const foreign: string[] = []
  page.on('console', (m) => m.type() === 'error' && errors.push(m.text()))
  page.on('pageerror', (e) => errors.push(e.message))
  context.on('request', (r) => {
    if (!r.url().startsWith(baseURL ?? '') && !/^(data|blob):/.test(r.url())) foreign.push(r.url())
  })
  await page.goto('/?desk=always')
  await state(page, 'running')
  for (const id of ['effects', 'devices', 'home-assistant', 'download'])
    await page.locator(`#${id}`).scrollIntoViewIfNeeded()
  await page.waitForTimeout(500)
  expect(errors).toEqual([])
  expect(foreign).toEqual([])
  expect(await context.cookies()).toEqual([])
})
