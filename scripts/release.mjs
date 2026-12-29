// Local release helper. CI may supply the same Tauri signing variables from secrets.
import { existsSync, readFileSync, readdirSync, mkdirSync, copyFileSync } from 'node:fs'
import { resolve, join, delimiter, dirname } from 'node:path'
import { execFileSync } from 'node:child_process'
import { homedir } from 'node:os'

const [target, bundles] = process.argv.slice(2)
const env = { ...process.env }
// Rust includes source paths in diagnostic messages. Keep developer identifiers
// out of release binaries, including dependencies built from the local registry.
const remap = [homedir(), process.cwd()].map(
  (from, i) => '--remap-path-prefix=' + from + '=' + (i ? '/build/watcher' : '/build/home'),
)
const flags = env.CARGO_ENCODED_RUSTFLAGS?.split('\x1f') || env.RUSTFLAGS?.trim().split(/\s+/) || []
env.CARGO_ENCODED_RUSTFLAGS = [...flags.filter(Boolean), ...remap].join('\x1f')
delete env.RUSTFLAGS
const key = resolve('.local/signing/watcher.key')
if (!env.TAURI_SIGNING_PRIVATE_KEY && existsSync(key)) env.TAURI_SIGNING_PRIVATE_KEY = key
if (!env.WATCHER_UPDATE_PUBLIC_KEY && existsSync(key + '.pub'))
  env.WATCHER_UPDATE_PUBLIC_KEY = readFileSync(key + '.pub', 'utf8').trim()
if (!env.WATCHER_UPDATE_PUBLIC_KEY || !env.TAURI_SIGNING_PRIVATE_KEY) {
  throw new Error(
    'Set WATCHER_UPDATE_PUBLIC_KEY and TAURI_SIGNING_PRIVATE_KEY, or supply the local key pair described in README.md.',
  )
}
env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ??= ''
const official = resolve('release/watcher.pub')
if (
  existsSync(official) &&
  readFileSync(official, 'utf8').trim() === env.WATCHER_UPDATE_PUBLIC_KEY.trim()
) {
  env.WATCHER_UPDATE_URL ??= 'https://github.com/hobbychive/Watcher/releases/latest/download/latest.json'
}
const config = {
  bundle: { createUpdaterArtifacts: true },
  plugins: { updater: { pubkey: env.WATCHER_UPDATE_PUBLIC_KEY, requireSignedVersion: true } },
}
const args = ['node_modules/@tauri-apps/cli/tauri.js', 'build', '--ci']
if (target) args.push('--target', target)
if (bundles) config.bundle.targets = bundles.split(',')
if (target?.includes('apple-darwin') && !env.APPLE_SIGNING_IDENTITY)
  config.bundle.macOS = { signingIdentity: '-' }
if (target === 'x86_64-pc-windows-gnullvm' && process.platform === 'darwin') {
  const llvm = env.LLVM_MINGW_HOME || resolve('.local/llvm-mingw')
  const nsis = env.NSIS_HOME || resolve('.local/nsis')
  env.PATH = [join(llvm, 'bin'), join(nsis, 'bin'), env.PATH].join(delimiter)
  env.NSISDIR = join(nsis, 'share/nsis')
  env.CC_x86_64_pc_windows_gnullvm = 'x86_64-w64-mingw32-clang'
  env.AR_x86_64_pc_windows_gnullvm = 'x86_64-w64-mingw32-ar'
  env.CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER = 'x86_64-w64-mingw32-clang'
  const extra = resolve('.local/windows-runtime')
  mkdirSync(extra, { recursive: true })
  copyFileSync(join(llvm, 'x86_64-w64-mingw32/bin/libunwind.dll'), join(extra, 'libunwind.dll'))
  copyFileSync(join(llvm, 'LICENSE.TXT'), join(extra, 'LLVM-LICENSE.txt'))
  const cargo = JSON.parse(
    execFileSync(
      'cargo',
      [
        'metadata',
        '--manifest-path',
        'src-tauri/Cargo.toml',
        '--locked',
        '--filter-platform',
        target,
        '--format-version',
        '1',
      ],
      { encoding: 'utf8', maxBuffer: 32 * 1024 * 1024 },
    ),
  )
  const loader = cargo.packages.find(p => p.name === 'webview2-com-sys')
  copyFileSync(
    join(dirname(loader.manifest_path), 'x64/WebView2Loader.dll'),
    join(extra, 'WebView2Loader.dll'),
  )
  config.bundle.resources = Object.fromEntries(
    ['libunwind.dll', 'LLVM-LICENSE.txt', 'WebView2Loader.dll'].map(name => [join(extra, name), name]),
  )
  config.bundle.resources['THIRD-PARTY-NOTICES.txt'] = 'THIRD-PARTY-NOTICES.txt'
}
args.push('--config', JSON.stringify(config), '--', '--locked')
execFileSync(process.execPath, args, { env, stdio: 'inherit' })

// Tauri embeds Vite's output separately for each architecture. If another
// build empties dist at that moment a signed binary can have no UI at all.
const assets = readdirSync('dist/assets').filter(name => /\.(js|css|woff2)$/.test(name))
if (!assets.some(name => name.endsWith('.js')) || !assets.some(name => name.endsWith('.css'))) {
  throw new Error('Frontend assets are missing. Run one release build at a time.')
}
const targets =
  target === 'universal-apple-darwin' ? ['aarch64-apple-darwin', 'x86_64-apple-darwin'] : [target]
for (const arch of targets) {
  const windows = arch ? arch.includes('windows') : process.platform === 'win32'
  const root = env.CARGO_TARGET_DIR || 'src-tauri/target'
  const binary = join(root, arch || '', 'release', windows ? 'watcher.exe' : 'watcher')
  const bytes = readFileSync(binary)
  for (const name of assets) {
    if (!bytes.includes('assets/' + name)) {
      throw new Error(`Missing ${name} in ${binary}. Rebuild before publishing.`)
    }
  }
  console.log(`Verified ${assets.length} frontend assets in ${binary}.`)
}
