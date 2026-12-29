// `npm run unused` (a gate): fails when src holds code nothing uses, so old copies cannot pile up again.
//   orphan     a file main.tsx never reaches through imports (tests do not count as users), or a `*.fixtures.ts`
//              file no test imports
//   unused     an export no file uses, its own file and tests included (a fixture: no test uses it)
//   test-only  an export only tests use (delete it with its tests, or make it a helper inside the test)
// Stock shadcn files (src/components/ui) are checked as files only: an unused one is removed and added back with the
// CLI when a screen needs it. Imports are read with a regular expression, not a parser (TypeScript 7 has no JS API):
// comments are left out, but a name that only appears in a string of another file still counts as used, and
// `export { a }` lists are not read, so this can miss, never over-report.
import { globSync, readFileSync } from 'node:fs'
import path from 'node:path'

const src = path.join(import.meta.dirname, '..', 'src')
const rel = (file) => path.relative(src, file).replaceAll('\\', '/')
// test code: test files and the fixtures several of them share
const isTestFile = (file) => /\.test\.tsx?$/.test(file)
const isFixtures = (file) => /\.fixtures\.tsx?$/.test(file)
const isTest = (file) => isTestFile(file) || isFixtures(file)
// the server's sample answers: the type check is what uses them
const isGenerated = (file) => file.endsWith('.gen.ts')

// a name inside a comment is not a use ("//" after a quote or a colon is a string or a URL, left alone)
const withoutComments = (code) => code.replace(/\/\*[\s\S]*?\*\//g, '').replace(/(^|[^:'"`])\/\/.*$/gm, '$1')

const files = globSync('**/*.{ts,tsx}', { cwd: src }).map((f) => path.join(src, f))
const text = new Map(files.map((f) => [f, withoutComments(readFileSync(f, 'utf8'))]))

function resolve(from, spec) {
  const base = spec.startsWith('@/') ? path.join(src, spec.slice(2)) : spec.startsWith('.') ? path.resolve(path.dirname(from), spec) : null
  return base && [base, `${base}.ts`, `${base}.tsx`].find((candidate) => text.has(candidate))
}

// every file main.tsx reaches
const importRe = /(?:\bfrom\s*|\bimport\s*\(\s*|\bimport\s+)['"]([^'"\n]+)['"]/g
const reached = new Set()
const queue = [path.join(src, 'main.tsx')]
while (queue.length) {
  const file = queue.pop()
  if (reached.has(file)) continue
  reached.add(file)
  for (const [, spec] of text.get(file).matchAll(importRe)) {
    const target = resolve(file, spec)
    if (target) queue.push(target)
  }
}

const problems = []
for (const file of files) {
  if (!reached.has(file) && !isTest(file) && !isGenerated(file) && !file.endsWith('.d.ts')) problems.push(`orphan     ${rel(file)}`)
}
// fixtures live only as long as a test imports them
const testImports = new Set(
  files.filter(isTest).flatMap((file) => [...text.get(file).matchAll(importRe)].map(([, spec]) => resolve(file, spec)).filter(Boolean)),
)
for (const file of files.filter(isFixtures)) {
  if (!testImports.has(file)) problems.push(`orphan     ${rel(file)} (no test imports it)`)
}

const exportRe = /^export\s+(?:default\s+)?(?:async\s+)?(?:const|let|function\*?|class|type|interface|enum)\s+([A-Za-z0-9_$]+)/gm
for (const [file, body] of text) {
  if (isTestFile(file) || isGenerated(file) || rel(file).startsWith('components/ui/')) continue
  for (const [, name] of body.matchAll(exportRe)) {
    const word = new RegExp(`\\b${name.replaceAll('$', '\\$')}\\b`, 'g')
    const usesIn = (other) => text.get(other).match(word)?.length ?? 0
    const others = files.filter((other) => other !== file && usesIn(other) > 0)
    // a fixture is used by the tests that share it; other code by another source file, or by its own file beyond the
    // declaration (then a test may import it too)
    if ((isFixtures(file) ? others.length > 0 : others.some((other) => !isTest(other))) || usesIn(file) > 1) continue
    problems.push(`${others.length ? 'test-only ' : 'unused    '} ${rel(file)}: ${name}`)
  }
}

if (problems.length) {
  console.error(problems.sort().join('\n'))
  console.error(`\n${problems.length} unused ${problems.length === 1 ? 'piece' : 'pieces'} of code in src`)
  process.exitCode = 1
} else {
  console.log(`unused: 0 (${files.length} files checked)`)
}
