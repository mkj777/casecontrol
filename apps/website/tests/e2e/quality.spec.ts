import AxeBuilder from '@axe-core/playwright'
import { expect, type Page, test } from '@playwright/test'

const icon = (page: Page) => page.getByRole('button', { name: 'CaseControl panel' })

async function ready(page: Page, address = '/') {
  await page.goto(address)
  await expect(page.locator('html')).toHaveAttribute('data-ready', '')
}

test('no error, and no other server is asked (NFR-5, NFR-6)', async ({ page, baseURL, context }) => {
  const errors: string[] = []
  const foreign: string[] = []
  page.on('console', (m) => m.type() === 'error' && errors.push(m.text()))
  page.on('pageerror', (e) => errors.push(e.message))
  context.on('request', (r) => {
    if (!r.url().startsWith(baseURL ?? '') && !/^(data|blob):/.test(r.url())) foreign.push(r.url())
  })
  await ready(page, '/?desk=always')
  for (const id of ['effects', 'devices', 'home-assistant', 'download'])
    await page.locator(`#${id}`).scrollIntoViewIfNeeded()
  await page.waitForTimeout(500)
  expect(errors).toEqual([])
  expect(foreign).toEqual([])
  expect(await context.cookies()).toEqual([])
})

test('axe finds nothing, panel open and closed (NFR-3)', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await ready(page)
  const check = async () => {
    const { violations } = await new AxeBuilder({ page })
      .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice'])
      .analyze()
    expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(', ')}`)).toEqual([])
  }
  await check()
  await icon(page).click()
  await check()
})

test('nothing sticks out sideways, from 320 px on (NFR-4)', async ({ page }) => {
  await ready(page)
  for (const width of [320, 390, 768, 1024, 1440, 1920]) {
    await page.setViewportSize({ width, height: 800 })
    const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)
    expect(over, `${width} px`).toBeLessThanOrEqual(0)
  }
})

test('the keyboard reaches everything and shows where it is (NFR-7)', async ({ page, isMobile }) => {
  test.skip(isMobile, 'a phone has no Tab key')
  await ready(page)
  await page.keyboard.press('Tab')
  await expect(page.getByRole('link', { name: 'Skip to content' })).toBeFocused()
  const seen = new Set<string>()
  for (let i = 0; i < 70; i++) {
    await page.keyboard.press('Tab')
    const now = await page.evaluate(() => {
      const e = document.activeElement as HTMLElement | null
      if (!e || e === document.body) return null
      const shown = [e, e.parentElement, e.nextElementSibling].some((n) => {
        if (!n) return false
        const s = getComputedStyle(n)
        return s.outlineStyle !== 'none' && Number.parseFloat(s.outlineWidth) >= 2
      })
      return { name: `${e.getAttribute('aria-label') ?? e.textContent ?? ''}`.trim().slice(0, 40), tag: e.tagName, shown }
    })
    if (!now) continue
    expect(now.shown, `focus on ${now.tag} ${now.name}`).toBe(true)
    seen.add(now.name)
  }
  expect([...seen].some((n) => n.startsWith('Download'))).toBe(true)
  expect(seen.size).toBeGreaterThan(20)
})

test('what the page needs first is small (NFR-8, FR-20)', async ({ page }) => {
  const sizes: { url: string; bytes: Promise<number> }[] = []
  page.on('requestfinished', (r) => {
    if (/\.js$/.test(new URL(r.url()).pathname)) sizes.push({ url: r.url(), bytes: r.sizes().then((s) => s.responseBodySize) })
  })
  await ready(page)
  await page.waitForLoadState('networkidle')
  const first = await Promise.all(sizes.filter((s) => !/desk/.test(s.url)).map((s) => s.bytes))
  expect(first.reduce((a, b) => a + b, 0)).toBeLessThanOrEqual(170 * 1024)
  await expect(page.locator('script[src*="desk"], link[rel="modulepreload"][href*="desk"]')).toHaveCount(0)
})
