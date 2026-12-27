// Measures the built site (or SITE=https://…) with Lighthouse, as a phone and as a desktop, and compares it with the
// limits of the PRD (NFR-1, NFR-2). The middle of three measurements counts.
import { mkdirSync, writeFileSync } from 'node:fs'
import { chromium } from '@playwright/test'
import { launch } from 'chrome-launcher'
import lighthouse, { desktopConfig } from 'lighthouse'

const LEAST = { performance: 90, accessibility: 100, 'best-practices': 100, seo: 100 }
const MOST = { 'largest-contentful-paint': 2500, 'cumulative-layout-shift': 0.05, 'total-blocking-time': 200 }

// GPU=1 shows the 3D desk where there is a graphics card; without one the picture takes its place
const gpu = process.env.GPU ? ['--enable-gpu', '--ignore-gpu-blocklist'] : ['--disable-gpu']
// GitHub's Ubuntu does not let this Chromium build its sandbox, and without one it does not start; it only opens our site
const sandbox = process.env.CI ? ['--no-sandbox'] : []
const own = !process.env.SITE
process.env.PORT ??= '4174'
if (own) await import('./serve.mjs')
const site = process.env.SITE ?? `http://localhost:${process.env.PORT}/`
// a preview on Vercel may not be indexed, that is as it should be
const preview = site.includes('.vercel.app')
const chrome = await launch({
  chromePath: chromium.executablePath(),
  chromeFlags: ['--headless=new', '--no-first-run', ...sandbox, ...gpu],
})
const wrong = []
mkdirSync('lighthouse', { recursive: true })
try {
  for (const [name, config] of [
    ['phone', undefined],
    ['desktop', desktopConfig],
  ]) {
    const runs = []
    for (let i = 0; i < 3; i++)
      runs.push(
        await lighthouse(
          site,
          { port: chrome.port, output: 'html', logLevel: 'error', skipAudits: preview ? ['is-crawlable'] : [] },
          config,
        ),
      )
    runs.sort((a, b) => a.lhr.categories.performance.score - b.lhr.categories.performance.score)
    const { lhr, report } = runs[1]
    writeFileSync(`lighthouse/${name}.html`, report)
    const line = [name.padEnd(8)]
    for (const [id, least] of Object.entries(LEAST)) {
      const score = Math.round((lhr.categories[id]?.score ?? 0) * 100)
      line.push(`${id} ${score}`)
      if (score >= least) continue
      const why = lhr.categories[id].auditRefs
        .filter((a) => a.weight && (lhr.audits[a.id].score ?? 1) < 1)
        .map((a) => a.id)
      wrong.push(`${name}: ${id} is ${score}, not ${least} (${why.join(', ')})`)
    }
    for (const [id, most] of Object.entries(MOST)) {
      const { numericValue = Number.NaN, displayValue } = lhr.audits[id]
      line.push(`${id} ${displayValue}`)
      if (!(numericValue <= most)) wrong.push(`${name}: ${id} is ${displayValue}, the limit is ${most}`)
    }
    console.log(line.join('  '))
  }
} finally {
  try {
    chrome.kill()
  } catch {
    // Windows sometimes keeps the folder of the browser for a moment
  }
}
for (const w of wrong) console.error(w)
process.exit(wrong.length ? 1 : 0)
