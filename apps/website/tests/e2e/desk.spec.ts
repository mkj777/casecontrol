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
      const bitmap = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob()).catch(() => null)
      if (!bitmap) return [0, 0, 0]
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
  await expect.poll(async () => { const [r = 0, , b = 0] = await light(); return r / (b + 1) }, { timeout: 30_000 }).toBeGreaterThan(1.3)
  await panel.getByRole('button', { name: 'Blue' }).click()
  await expect.poll(async () => { const [r = 0, , b = 0] = await light(); return b / (r + 1) }, { timeout: 30_000 }).toBeGreaterThan(1.3)
})

test('with reduced motion it stands still (FR-21)', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await page.goto('/?desk=always')
  await state(page, 'still')
  const one = await page.screenshot()
  await page.waitForTimeout(700)
  expect((await page.screenshot()).equals(one)).toBe(true)
})

test('without WebGL a picture takes its place (FR-22)', async ({ page }) => {
  await page.addInitScript(() => {
    // biome-ignore lint/performance/noDelete: this browser has none
    delete (window as { OffscreenCanvas?: unknown }).OffscreenCanvas
  })
  await page.goto('/')
  await state(page, 'picture')
  const img = desk(page).locator('img')
  await expect(img).toBeVisible()
  expect(await img.evaluate((i: HTMLImageElement) => i.decode().then(() => i.naturalWidth))).toBeGreaterThan(0)
  expect(page.workers()).toHaveLength(0)
})
