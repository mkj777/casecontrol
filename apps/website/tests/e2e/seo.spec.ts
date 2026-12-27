import { expect, test } from '@playwright/test'

const SITE = 'https://casecontrol.maximiliankielholz.de/'

test.use({ javaScriptEnabled: false })

test('title, description, address and preview (FR-30)', async ({ page, request }) => {
  await page.goto('/')
  const title = await page.title()
  expect(title).toContain('CaseControl')
  expect(title.length).toBeLessThanOrEqual(60)
  const meta = async (name: string) =>
    (await page.locator(`meta[name="${name}"], meta[property="${name}"]`).getAttribute('content')) ?? ''
  const description = await meta('description')
  expect(description.length).toBeGreaterThan(80)
  expect(description.length).toBeLessThanOrEqual(160)
  await expect(page.locator('link[rel="canonical"]')).toHaveAttribute('href', SITE)
  await expect(page.locator('html')).toHaveAttribute('lang', 'en')
  expect(await meta('og:url')).toBe(SITE)
  expect(await meta('og:title')).toBeTruthy()
  expect(await meta('twitter:card')).toBe('summary_large_image')
  const image = await meta('og:image')
  expect(image.startsWith(SITE)).toBe(true)
  const file = await request.get(new URL(image).pathname)
  expect(file.ok()).toBe(true)
  expect([await meta('og:image:width'), await meta('og:image:height')]).toEqual(['1200', '630'])
})

test('structured data has the facts and nothing else (FR-31)', async ({ page }) => {
  await page.goto('/')
  const data = JSON.parse((await page.locator('script[type="application/ld+json"]').textContent()) ?? '{}')
  expect(data['@context']).toBe('https://schema.org')
  const byType = (type: string) => data['@graph'].find((n: { '@type': string }) => n['@type'] === type)
  expect(byType('WebSite').url).toBe(SITE)
  expect(byType('Person').name).toBe('Maximilian Kielholz')
  const app = byType('SoftwareApplication')
  expect(app.name).toBe('CaseControl')
  expect(app.operatingSystem).toBe('Windows 11')
  expect(app.offers).toMatchObject({ price: 0, priceCurrency: 'EUR' })
  expect(app.downloadUrl).toBe('https://github.com/mkj777/CaseControl/releases/latest')
  expect(app.author['@id']).toBe(byType('Person')['@id'])
  expect(JSON.stringify(data)).not.toMatch(/aggregateRating|review/i)
})

test('robots.txt and sitemap (FR-32)', async ({ request }) => {
  const robots = await (await request.get('/robots.txt')).text()
  expect(robots).toMatch(/User-agent: \*\s+Allow: \//)
  expect(robots).toContain(`Sitemap: ${SITE}sitemap.xml`)
  expect(await (await request.get('/sitemap.xml')).text()).toContain(`<loc>${SITE}</loc>`)
})

test('an unknown address answers 404 and leads back (FR-33)', async ({ page }) => {
  const answer = await page.goto('/nothing-here')
  expect(answer?.status()).toBe(404)
  await expect(page.locator('meta[name="robots"]')).toHaveAttribute('content', 'noindex')
  await expect(page.locator('main').getByRole('link')).toHaveAttribute('href', '/')
})

test('headings go down without gaps (FR-34)', async ({ page }) => {
  await page.goto('/')
  const levels = await page.locator('h1, h2, h3, h4').evaluateAll((all) => all.map((h) => Number(h.tagName[1])))
  expect(levels[0]).toBe(1)
  for (const [i, level] of levels.entries()) if (i) expect(level - (levels[i - 1] ?? 0)).toBeLessThanOrEqual(1)
})
