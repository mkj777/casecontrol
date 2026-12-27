import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'

const DOWNLOAD = 'https://github.com/mkj777/CaseControl/releases/latest'

test.describe('without JavaScript', () => {
  test.use({ javaScriptEnabled: false })

  test('everything important is in the HTML (FR-1 to FR-9)', async ({ page }) => {
    await page.goto('/')
    await expect(page.locator('h1')).toHaveCount(1)
    await expect(page.locator('h1')).toContainText('CaseControl')
    await expect(page.locator('h1')).toContainText(/RGB/)
    const main = page.locator('main')
    for (const effect of [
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
      await expect(main).toContainText(effect)
    for (const device of [
      'MSI MAG B650 TOMAHAWK WIFI',
      'Wooting 60HE (ARM)',
      'Logitech G560',
      'Logitech PRO Wireless',
      'NVIDIA GeForce RTX 5080 Founders Edition',
    ])
      await expect(main).toContainText(device)
    for (const fact of [
      /no ads/i,
      /no telemetry/i,
      /no kernel driver/i,
      /administrator rights/i,
      /MQTT/,
      /off by default/i,
    ])
      await expect(main).toContainText(fact)
    expect(await main.locator('#home-assistant ol > li').count()).toBe(3)
  })
})

test('the first screen says what it is and leads to the download (US-001, FR-2)', async ({ page }) => {
  await page.goto('/')
  const download = page.locator('main').getByRole('link', { name: 'Download for Windows' }).first()
  await expect(download).toHaveAttribute('href', DOWNLOAD)
  await expect(download).toBeInViewport({ ratio: 1 })
  await expect(page.locator('h1')).toBeInViewport({ ratio: 0.9 })
  await expect(page.getByText(/Windows 11/).first()).toBeInViewport({ ratio: 1 })
  for (const link of await page.getByRole('link', { name: /download/i }).all())
    if (!(await link.getAttribute('href'))?.startsWith('#')) await expect(link).toHaveAttribute('href', DOWNLOAD)
})

test('never two download buttons on one screen: the bar comes after the first one (FR-2)', async ({ page }) => {
  await page.goto('/')
  await expect(page.locator('html')).toHaveAttribute('data-ready', '')
  const bar = page.getByRole('banner')
  const inBar = bar.getByRole('link', { name: 'Download' })
  const inPage = page.locator('main').getByRole('link', { name: 'Download for Windows' })
  await expect(inPage.first()).toBeInViewport()
  await expect(bar).not.toBeInViewport()
  await page.locator('#devices').evaluate((e) => e.scrollIntoView({ behavior: 'instant' }))
  await expect(inBar).toBeInViewport({ ratio: 1 })
  await expect(inPage.first()).not.toBeInViewport()
  await page.locator('#download').evaluate((e) => e.scrollIntoView({ behavior: 'instant' }))
  await expect(inPage.last()).toBeInViewport()
  await expect(bar).not.toBeInViewport()
  await page.evaluate(() => scrollTo({ top: 0, behavior: 'instant' }))
  await expect(inPage.first()).toBeInViewport()
  await expect(bar).not.toBeInViewport()
})

test('the footer leads to source, licence, imprint and privacy notice (FR-8)', async ({ page }) => {
  await page.goto('/')
  const footer = page.getByRole('contentinfo')
  for (const [name, href] of [
    ['Source code', 'https://github.com/mkj777/CaseControl'],
    ['Licence', 'https://github.com/mkj777/CaseControl/blob/main/LICENSE'],
    ['Imprint', 'https://www.maximiliankielholz.de/impressum'],
    ['Privacy', 'https://www.maximiliankielholz.de/datenschutz'],
  ] as const)
    await expect(footer.getByRole('link', { name })).toHaveAttribute('href', href)
})

test('pictures have a text and a size (FR-9)', async ({ page }) => {
  await page.goto('/')
  const pictures = page.locator('main img')
  expect(await pictures.count()).toBeGreaterThanOrEqual(3)
  for (const img of await pictures.all()) {
    expect((await img.getAttribute('alt'))?.length).toBeGreaterThan(10)
    expect(Number(await img.getAttribute('width'))).toBeGreaterThan(0)
    expect(Number(await img.getAttribute('height'))).toBeGreaterThan(0)
  }
})

test('owners of other hardware are asked to report it (FR-4)', async ({ page }) => {
  await page.goto('/')
  const devices = page.locator('#devices')
  await expect(devices.getByRole('heading', { level: 2 })).toHaveText(/tested on/i)
  await expect(devices).toContainText(/not limited to them/i)
  await expect(devices.getByRole('link', { name: 'Report your device' })).toHaveAttribute(
    'href',
    'https://github.com/mkj777/CaseControl/issues/new?template=device.yml',
  )
  // the form the link names is there
  expect(existsSync(join(import.meta.dirname, '../../../../.github/ISSUE_TEMPLATE/device.yml'))).toBe(true)
})

test('every link inside the page has a target', async ({ page }) => {
  await page.goto('/')
  const targets = await page
    .locator('a[href^="#"]')
    .evaluateAll((links) => links.map((a) => a.getAttribute('href') ?? ''))
  expect(targets.length).toBeGreaterThan(3)
  for (const target of targets) await expect(page.locator(target)).toHaveCount(1)
})
