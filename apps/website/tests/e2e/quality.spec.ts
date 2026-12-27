import AxeBuilder from '@axe-core/playwright'
import { expect, type Page, test } from '@playwright/test'

const icon = (page: Page) => page.getByRole('button', { name: 'CaseControl panel' })

async function ready(page: Page) {
  await page.goto('/')
  await expect(page.locator('html')).toHaveAttribute('data-ready', '')
}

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
      return {
        name: `${e.getAttribute('aria-label') ?? e.textContent ?? ''}`.trim().slice(0, 40),
        tag: e.tagName,
        shown,
      }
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
    if (/\.js$/.test(new URL(r.url()).pathname))
      sizes.push({ url: r.url(), bytes: r.sizes().then((s) => s.responseBodySize) })
  })
  await ready(page)
  await page.waitForLoadState('networkidle')
  const first = await Promise.all(sizes.filter((s) => !/desk/.test(s.url)).map((s) => s.bytes))
  expect(first.reduce((a, b) => a + b, 0)).toBeLessThanOrEqual(170 * 1024)
  await expect(page.locator('script[src*="desk"], link[rel="modulepreload"][href*="desk"]')).toHaveCount(0)
})

test('the icons of the effects stay in their place while they move', async ({ page }) => {
  await ready(page)
  await page.locator('#effects').scrollIntoViewIfNeeded()
  const outside = await page.locator('#effects [role=radio] svg.icon').evaluateAll((icons) =>
    icons.flatMap((icon) => {
      const place = icon.getBoundingClientRect()
      const wrong = new Set<string>()
      const moves = icon.getAnimations({ subtree: true })
      for (const m of moves) m.pause()
      for (let at = 0; at <= 1; at += 0.05) {
        for (const m of moves) m.currentTime = at * Number(m.effect?.getTiming().duration ?? 0)
        for (const shape of icon.querySelectorAll('path, circle')) {
          let { left, right } = shape.getBoundingClientRect()
          // what a frame inside the icon cuts off cannot be seen
          const frame = shape.closest('svg')
          const scale = (icon as SVGSVGElement).getScreenCTM()
          if (frame && scale && frame !== icon && getComputedStyle(frame).overflowX === 'hidden') {
            const from = scale.e + scale.a * frame.x.baseVal.value
            left = Math.max(left, from)
            right = Math.min(right, from + scale.a * frame.width.baseVal.value)
          }
          if (left < place.left - 1 || right > place.right + 1) wrong.add(icon.classList.value)
        }
      }
      return [...wrong]
    }),
  )
  expect(outside).toEqual([])
})
