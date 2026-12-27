import { expect, type Page, test } from '@playwright/test'

const panel = (page: Page) => page.getByRole('region', { name: 'CaseControl panel' })
const icon = (page: Page) => page.getByRole('button', { name: 'CaseControl panel' })
const effects = (page: Page) => page.getByRole('radiogroup', { name: 'Effects' })

/** The page with the panel open, on a wide and on a narrow screen. */
async function open(page: Page) {
  await page.goto('/')
  await expect(page.locator('html')).toHaveAttribute('data-ready', '')
  if (!(await panel(page).isVisible())) await icon(page).click()
  await expect(panel(page)).toBeVisible()
}

test('is open on a wide screen, behind its icon on a narrow one (FR-10, FR-15)', async ({ page, isMobile }) => {
  await page.goto('/')
  await expect(page.locator('html')).toHaveAttribute('data-ready', '')
  if (isMobile) {
    await expect(panel(page)).toBeHidden()
    await icon(page).click()
  }
  await expect(panel(page)).toBeVisible()
  await expect(icon(page)).toHaveAttribute('aria-expanded', 'true')
  await panel(page).getByRole('slider', { name: 'Hue and saturation' }).focus()
  await page.keyboard.press('Escape')
  await expect(panel(page)).toBeHidden()
  await expect(icon(page)).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(panel(page)).toBeVisible()
})

test('a low laptop screen keeps the brand free: the panel waits behind its icon (FR-10)', async ({
  page,
  isMobile,
}) => {
  test.skip(isMobile, 'a phone has its own rule')
  await page.setViewportSize({ width: 1280, height: 720 })
  await page.goto('/')
  await expect(page.locator('html')).toHaveAttribute('data-ready', '')
  await expect(panel(page)).toBeHidden()
  await icon(page).click()
  await expect(panel(page)).toBeVisible()
})

test('an effect in the panel is the effect of the list, and the other way round (FR-11)', async ({ page }) => {
  await open(page)
  await panel(page).getByRole('combobox', { name: 'Effect' }).click()
  await page.getByRole('option', { name: 'Fire' }).click()
  await expect(effects(page).getByRole('radio', { name: /Fire/ })).toBeChecked()
  await effects(page).getByRole('radio', { name: /Ocean/ }).click()
  if (!(await panel(page).isVisible())) await icon(page).click()
  await expect(panel(page).getByRole('combobox', { name: 'Effect' })).toContainText('Ocean')
})

test('a colour ends the effect, also typed or from the disc; undo brings it back (FR-12, FR-14)', async ({ page }) => {
  await open(page)
  const p = panel(page)
  const effect = p.getByRole('combobox', { name: 'Effect' })
  const hex = p.getByRole('textbox', { name: 'Hex' })
  const before = (await effect.textContent()) ?? ''
  expect(before).not.toContain('Solid')
  await p.getByRole('button', { name: 'Cyan' }).click()
  await expect(effect).toContainText('Solid')
  await expect(hex).toHaveValue('#00FFFF')
  await hex.fill('#ff0000')
  await hex.press('Enter')
  await expect(hex).toHaveValue('#FF0000')
  await p.getByRole('slider', { name: 'Hue and saturation' }).press('ArrowRight')
  await expect(hex).not.toHaveValue('#FF0000')
  for (let i = 0; i < 3; i++) await p.getByRole('button', { name: 'Undo' }).click()
  await expect(effect).toContainText(before)
})

test('the disc takes the mouse or the finger', async ({ page }) => {
  await open(page)
  const disc = panel(page).getByRole('slider', { name: 'Hue and saturation' })
  const box = await disc.boundingBox()
  if (!box) throw new Error('no disc')
  await disc.click({ position: { x: box.width - 4, y: box.height / 2 } })
  await expect(panel(page).getByRole('textbox', { name: 'Hex' })).toHaveValue(/^#FF[0-9A-F]{4}$/)
})

test('brightness and switches act on what is chosen (FR-13)', async ({ page }) => {
  await open(page)
  const p = panel(page)
  const brightness = p.getByRole('slider', { name: 'Brightness' })
  await expect(brightness).toHaveValue('100')
  await p.getByRole('radio', { name: 'Keyboard' }).click()
  await brightness.focus()
  for (let i = 0; i < 5; i++) await page.keyboard.press('ArrowLeft')
  await expect(brightness).toHaveValue('95')
  await p.getByRole('radio', { name: 'Everything' }).click()
  await expect(brightness).toHaveValue('100')
  await p.getByRole('switch', { name: 'Everything' }).click()
  for (const d of ['Mainboard', 'Graphics card', 'Keyboard', 'Mouse', 'Speakers'])
    await expect(p.getByRole('switch', { name: d })).not.toBeChecked()
  await p.getByRole('switch', { name: 'Mouse' }).click()
  await expect(p.getByRole('switch', { name: 'Mouse' })).toBeChecked()
  await expect(p.getByRole('switch', { name: 'Everything' })).toBeChecked()
})

test('the graphics card has no colour (FR-16)', async ({ page }) => {
  await open(page)
  await panel(page).getByRole('radio', { name: 'Graphics card' }).click()
  await expect(panel(page).getByText('White only')).toBeVisible()
  await expect(panel(page).getByRole('button', { name: 'Red' })).toBeDisabled()
  await expect(panel(page).getByRole('slider', { name: 'Brightness' })).toBeEnabled()
})
