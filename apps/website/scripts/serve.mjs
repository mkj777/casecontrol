// Serves dist/ as Vercel does: with the headers of vercel.json, compressed, and with 404.html for what is not there.
import { existsSync, readFileSync, statSync } from 'node:fs'
import { createServer } from 'node:http'
import { extname, join, normalize } from 'node:path'
import { brotliCompressSync } from 'node:zlib'

const dist = join(import.meta.dirname, '../dist')
const { headers: rules } = JSON.parse(readFileSync(join(import.meta.dirname, '../vercel.json'), 'utf8'))
const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.txt': 'text/plain; charset=utf-8',
  '.xml': 'application/xml',
  '.png': 'image/png',
  '.webp': 'image/webp',
  '.woff2': 'font/woff2',
}
/** Compressed once: it takes longer than everything else here. */
const compressed = new Map()
const port = Number(process.env.PORT ?? 4173)

createServer((request, response) => {
  const { pathname } = new URL(request.url ?? '/', 'http://localhost')
  let file = join(dist, normalize(decodeURIComponent(pathname)))
  if (!file.startsWith(dist)) file = dist
  if (pathname === '/') file = join(dist, 'index.html')
  const found = existsSync(file) && statSync(file).isFile()
  if (!found) file = join(dist, '404.html')
  for (const { source, headers } of rules)
    if (new RegExp(`^${source}$`).test(pathname)) for (const { key, value } of headers) response.setHeader(key, value)
  const type = TYPES[extname(file)] ?? 'application/octet-stream'
  response.setHeader('Content-Type', type)
  // only meant for addresses with https
  response.removeHeader('Strict-Transport-Security')
  let body = readFileSync(file)
  if (/text|xml/.test(type) && /\bbr\b/.test(request.headers['accept-encoding'] ?? '')) {
    const key = `${file} ${statSync(file).mtimeMs}`
    if (!compressed.has(key)) compressed.set(key, brotliCompressSync(body))
    body = compressed.get(key)
    response.setHeader('Content-Encoding', 'br')
  }
  response.writeHead(found ? 200 : 404).end(body)
}).listen(port, () => console.log(`http://localhost:${port}`))
