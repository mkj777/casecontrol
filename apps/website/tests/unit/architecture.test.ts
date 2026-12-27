// The domain knows nothing of React, three.js, the browser or the layers around it.
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, it } from 'vitest'

const src = join(import.meta.dirname, '../../src')
const files = readdirSync(src, { recursive: true, encoding: 'utf8' })
  .map((f) => f.replaceAll('\\', '/'))
  .filter((f) => /\.tsx?$/.test(f))
const imports = (file: string) =>
  [...readFileSync(join(src, file), 'utf8').matchAll(/(?:from|import)\s*\(?'([^']+)'/g)].map((m) => m[1] ?? '')

const LAYERS = ['domain', 'application', 'infrastructure', 'ui']

it('has a domain in every context', () => {
  for (const context of ['lighting', 'showroom', 'product'])
    expect(files.some((f) => f.startsWith(`${context}/domain/`))).toBe(true)
})

it.each(files.filter((f) => f.includes('/domain/')))('%s only knows domains', (file) => {
  for (const from of imports(file)) expect(from).toMatch(/^(\.\/|(\.\.\/)+(\w+\/)?domain\/)/)
  expect(readFileSync(join(src, file), 'utf8')).not.toMatch(/\b(window|document|navigator)\./)
})

it.each(files.filter((f) => f.includes('/application/')))('%s does not know the layers above it', (file) => {
  for (const from of imports(file)) expect(from).not.toMatch(/\/(ui|infrastructure)\/|^three/)
  expect(LAYERS).toContain(file.split('/')[1])
})
