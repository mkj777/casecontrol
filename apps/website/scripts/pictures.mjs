// Makes the pictures in public/ again, from the built site and from the pictures of the app:
//   CASECONTROL_SCALE=2 CASECONTROL_PICTURES=<folder> cargo nextest run -p casecontrol-desktop --features demo tour
//   npm run build && npm run serve &
//   node scripts/pictures.mjs <folder>
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { chromium } from '@playwright/test'

const [app] = process.argv.slice(2)
const to = (file) => join(import.meta.dirname, '../public', file)
const site = `http://localhost:${process.env.PORT ?? 4173}/`
const browser = await chromium.launch({
  channel: 'chromium',
  args: ['--enable-gpu', '--ignore-gpu-blocklist', ...(process.platform === 'win32' ? ['--use-angle=d3d11'] : [])],
})

/** Any picture the browser reads as WebP. */
async function webp(bytes, type, quality) {
  const page = await browser.newPage()
  const data = await page.evaluate(
    async ([source, quality]) => {
      const image = new Image()
      image.src = source
      await image.decode()
      const canvas = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height })
      canvas.getContext('2d').drawImage(image, 0, 0)
      return [canvas.toDataURL('image/webp', quality), image.width, image.height]
    },
    [`data:${type};base64,${bytes.toString('base64')}`, quality],
  )
  await page.close()
  return { bytes: Buffer.from(data[0].split(',')[1], 'base64'), width: data[1], height: data[2] }
}

async function desk(width, height, css, options = {}) {
  const page = await browser.newPage({ viewport: { width, height } })
  await page.goto(`${site}?desk=always`)
  await page.addStyleTag({ content: css })
  await page.waitForFunction(() => document.querySelector('[data-desk]')?.dataset.desk === 'running')
  await page.waitForTimeout(4500)
  const png = await page.screenshot(options)
  await page.close()
  return png
}

if (app) {
  mkdirSync(to('app'), { recursive: true })
  for (const [from, name] of [
    ['home', 'panel'],
    ['leds-keyboard', 'leds'],
    ['programs', 'programs'],
  ]) {
    const picture = await webp(readFileSync(join(app, `${from}.bmp`)), 'image/bmp', 0.9)
    writeFileSync(to(`app/${name}.webp`), picture.bytes)
    console.log(name, picture.width, picture.height, picture.bytes.length)
  }
}

// the desk alone, see-through where nothing stands
const alone = `html, body { background: none !important } #root > :not([data-desk]) { visibility: hidden }`
for (const [name, width, height] of [
  ['desk-wide', 1920, 1200],
  ['desk-tall', 780, 1688],
]) {
  const picture = await webp(await desk(width, height, alone, { omitBackground: true }), 'image/png', 0.8)
  writeFileSync(to(`${name}.webp`), picture.bytes)
  console.log(name, picture.bytes.length)
}

const card = `header, [data-dock], .shade-corner + h1 ~ div { display: none !important }
  h1 .brand { padding-top: 1.5rem !important } h1 .display { bottom: 2.5rem !important }`
const og = await desk(1200, 630, card)
writeFileSync(to('og.png'), og)
console.log('og', og.length)
await browser.close()
