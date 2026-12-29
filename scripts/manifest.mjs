// Assemble a static Tauri update manifest only after both signatures verify.
// No network write or GitHub credential is used by this command.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { join, resolve } from 'node:path'
import { readFileSync, writeFileSync, lstatSync } from 'node:fs'

const { version } = JSON.parse(readFileSync('package.json', 'utf8'))
const bundles = resolve(process.argv[2] || 'artifacts')
const root = new URL(
  process.argv[3] || 'https://github.com/hobbychive/Watcher/releases/download/v' + version + '/',
)
if (
  root.protocol !== 'https:' ||
  root.username ||
  root.password ||
  root.search ||
  root.hash ||
  !root.pathname.endsWith('/')
) {
  throw new Error(
    'Supply an HTTPS base URL ending with a slash, without credentials, query or fragment.',
  )
}
const windows = 'Watcher_' + version + '_x64-setup.exe'
const mac = 'Watcher.app.tar.gz'
const dmg = 'Watcher_' + version + '_universal.dmg'
const files = [dmg, windows, windows + '.sig', mac, mac + '.sig']
for (const name of files) {
  const info = lstatSync(join(bundles, name))
  if (!info.isFile() || !info.size) throw new Error('Missing regular release file: ' + name)
}
execFileSync(
  'cargo',
  [
    'run',
    '--locked',
    '--manifest-path',
    'src-tauri/Cargo.toml',
    '--example',
    'verify_release',
    '--',
    process.env.WATCHER_PUBLIC_KEY_PATH || 'release/watcher.pub',
    join(bundles, mac),
    join(bundles, windows),
  ],
  { stdio: 'inherit' },
)
const entry = name => ({
  url: new URL(name, root).href,
  signature: readFileSync(join(bundles, name + '.sig'), 'utf8').trim(),
})
const manifest = {
  version,
  notes: 'Watcher ' + version,
  pub_date: new Date().toISOString(),
  platforms: {
    'darwin-aarch64': entry(mac),
    'darwin-x86_64': entry(mac),
    'windows-x86_64': entry(windows),
  },
}
const write = (name, text) => {
  const file = join(bundles, name)
  // Replace only generated, regular manifest files.
  try {
    if (!lstatSync(file).isFile()) throw new Error('Unsafe output path: ' + file)
  } catch (error) {
    if (error.code !== 'ENOENT') throw error
  }
  writeFileSync(file, text + '\n')
}
write('latest.json', JSON.stringify(manifest, null, 2))
write(
  'SHA256SUMS',
  [...files, 'latest.json']
    .sort()
    .map(
      name =>
        createHash('sha256')
          .update(readFileSync(join(bundles, name)))
          .digest('hex') +
        '  ' +
        name,
    )
    .join('\n'),
)
console.log('Created latest.json and SHA256SUMS.')
