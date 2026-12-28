// `npm run licences` (a gate): fails when a package has a licence that is not on the list. The lock file says what each has.
import { readFileSync } from 'node:fs'

// the same list as deny.toml, and OFL-1.1 for the fonts: it allows use and delivery with a program, not selling them alone
const ALLOWED = new Set(['MIT', 'Apache-2.0', 'BSD-2-Clause', 'BSD-3-Clause', 'ISC', 'Zlib', 'CC0-1.0', 'Unlicense', '0BSD', 'OFL-1.1'])
// only builds the screens, unchanged: nothing of it is delivered with them
const BUILD_ONLY = new Set(['MPL-2.0'])

const { packages } = JSON.parse(readFileSync(new URL('../package-lock.json', import.meta.url), 'utf8'))
const refused = Object.entries(packages)
  .filter(([folder]) => folder)
  .filter(([, p]) => !ALLOWED.has(p.license) && !(p.dev && BUILD_ONLY.has(p.license)))
  .map(([folder, p]) => `${folder.replace('node_modules/', '')} ${p.version}: ${p.license ?? 'no licence'}`)

if (refused.length) {
  console.error(`Licences that are not on the list:\n${refused.join('\n')}`)
  process.exit(1)
}
console.log(`licences: ${Object.keys(packages).length - 1} packages, all on the list`)
