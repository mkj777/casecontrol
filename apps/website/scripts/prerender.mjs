// Puts the finished page into dist/index.html, so that all of it is there without JavaScript, and makes the 404 page.
import { readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'

const { DESCRIPTION, render, SITE, structuredData, TITLE } = await import('../dist-server/entry-server.js')
const at = (file) => new URL(`../dist/${file}`, import.meta.url)
const text = (s) => s.replaceAll('&', '&amp;').replaceAll('"', '&quot;').replaceAll('<', '&lt;')

const fonts = readdirSync(at('assets')).filter((f) => f.endsWith('.woff2'))
const head = [
  `<title>${text(TITLE)}</title>`,
  `<meta name="description" content="${text(DESCRIPTION)}" />`,
  `<link rel="canonical" href="${SITE}" />`,
  ...fonts.map((f) => `<link rel="preload" href="/assets/${f}" as="font" type="font/woff2" crossorigin />`),
  `<meta property="og:type" content="website" />`,
  `<meta property="og:site_name" content="CaseControl" />`,
  `<meta property="og:url" content="${SITE}" />`,
  `<meta property="og:title" content="${text(TITLE)}" />`,
  `<meta property="og:description" content="${text(DESCRIPTION)}" />`,
  `<meta property="og:image" content="${SITE}og.png" />`,
  `<meta property="og:image:width" content="1200" />`,
  `<meta property="og:image:height" content="630" />`,
  `<meta property="og:image:alt" content="A desk in the dark: a PC with lit fans, a keyboard, a mouse and two speakers in the same colours." />`,
  `<meta name="twitter:card" content="summary_large_image" />`,
  `<script type="application/ld+json">${JSON.stringify(structuredData).replaceAll('<', '\\u003c')}</script>`,
].join('\n    ')

const page = readFileSync(at('index.html'), 'utf8')
const fill = (html, what, by) => {
  if (!html.includes(what)) throw new Error(`index.html has no ${what}`)
  return html.replace(what, () => by)
}
writeFileSync(at('index.html'), fill(fill(page, '<!--head-->', head), '<!--page-->', render()))

const lost = `<main class="grid min-h-svh place-content-center gap-5 px-5 text-center">
      <h1 class="display text-5xl">This light is off</h1>
      <p>There is no page at this address.</p>
      <p><a class="underline underline-offset-4" href="/">Go to CaseControl</a></p>
    </main>`
writeFileSync(
  at('404.html'),
  fill(
    fill(
      page,
      '<!--head-->',
      '<title>Page not found, CaseControl</title>\n    <meta name="robots" content="noindex" />',
    ),
    '<!--page-->',
    lost,
  ).replace(/\s*<script type="module".*?<\/script>|\s*<link rel="modulepreload".*?>/g, ''),
)
rmSync(new URL('../dist-server', import.meta.url), { recursive: true })
