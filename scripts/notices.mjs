// Regenerate when Cargo.lock or package-lock.json changes. This script only
// reads the local dependency trees installed by cargo and npm.
import { dirname, join } from 'node:path'
import { execFileSync } from 'node:child_process'
import { readFileSync, readdirSync, writeFileSync, statSync } from 'node:fs'

const read = path => readFileSync(path, 'utf8').replace(/\r\n?/g, '\n').trim()
const crates = new Map()
for (const target of [
  'aarch64-apple-darwin',
  'x86_64-apple-darwin',
  'x86_64-pc-windows-gnullvm',
  'x86_64-pc-windows-msvc',
]) {
  const metadata = JSON.parse(
    execFileSync(
      'cargo',
      [
        'metadata',
        '--locked',
        '--format-version',
        '1',
        '--manifest-path',
        'src-tauri/Cargo.toml',
        '--filter-platform',
        target,
      ],
      { maxBuffer: 32 * 1024 * 1024 },
    ),
  )
  for (const p of metadata.packages) if (p.source) crates.set(p.name + ' ' + p.version, p)
}

const sections = new Map()
function add(label, text) {
  if (!text || text.includes('\0')) throw new Error('Invalid notice for ' + label)
  if (!sections.has(text)) sections.set(text, new Set())
  sections.get(text).add(label)
}
function files(dir) {
  return readdirSync(dir)
    .sort()
    .filter(name => /^(licen[cs]e|copying|notice|copyright|unlicense)(\.|-|_|$)/i.test(name))
    .map(n => join(dir, n))
    .filter(n => statSync(n).isFile())
}
const lock = JSON.parse(read('package-lock.json'))
const names = [
  'react',
  'react-dom',
  'scheduler',
  'lucide-react',
  '@tauri-apps/api',
  'tailwindcss',
  'pretendard',
]
const inventory = []
for (const n of names) {
  const path = join('node_modules', n)
  const p = lock.packages['node_modules/' + n]
  const id = n + ' ' + p.version
  inventory.push(id + ' | ' + p.license + ' | https://npmjs.com/package/' + n + '/v/' + p.version)
  for (const f of n === 'pretendard' ? ['third-party/Pretendard-OFL.txt'] : files(path)) add(id, read(f))
}
for (const [id, p] of [...crates].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) {
  inventory.push(
    id +
      ' | ' +
      (p.license || 'See distribution') +
      ' | https://crates.io/crates/' +
      p.name +
      '/' +
      p.version,
  )
  let paths = files(dirname(p.manifest_path))
  if (p.license_file) paths.push(p.license_file)
  if (!paths.length) {
    if (/^(objc2|dispatch2|block2)/.test(p.name)) paths = ['third-party/objc2-LICENSE.txt']
    if (/^webview2-com/.test(p.name)) paths = ['third-party/webview2-rs-LICENSE.txt']
    if (p.name === 'mac-notification-sys') paths = ['third-party/mac-notification-LICENSE.txt']
    const related = {
      selectors: 'cssparser',
      'alloc-stdlib': 'alloc-no-stdlib',
      'tauri-plugin': 'tauri',
    }[p.name]
    if (related) paths = files(dirname([...crates.values()].find(x => x.name === related).manifest_path))
  }
  if (!paths.length) throw new Error('Check licensing for ' + id)
  for (const path of paths) add(id, read(path))
}
for (const name of ['LICENSE', 'NOTICE'])
  add('Microsoft WebView2 Loader (Windows)', read('third-party/WebView2-' + name + '.txt'))
const header = [
  'Watcher • Open source and third-party notices',
  read('LICENSE'),
  'Dependency inventory',
  'Includes platform-specific components and build dependencies. Each package remains under its own license. Source links refer to the upstream package versions.',
  inventory.join('\n'),
]
const body = [...sections.entries()].map(([text, ids]) => [...ids].sort().join(', ') + '\n\n' + text)
writeFileSync(
  'src-tauri/THIRD-PARTY-NOTICES.txt',
  [...header, ...body].join('\n\n' + '='.repeat(72) + '\n\n') + '\n',
)
console.log('Wrote notices for ' + inventory.length + ' packages.')
