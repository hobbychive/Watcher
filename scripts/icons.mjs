import { mkdirSync, copyFileSync } from 'node:fs'
import { execFileSync } from 'node:child_process'
import { join } from 'node:path'

const work = '.local/icons'
const out = 'src-tauri/icons'
for (const dir of [work, out, 'public']) mkdirSync(dir, { recursive: true })
for (const args of [['assets/watcher.png'], ['assets/tray.svg', '-p', '40']]) {
  execFileSync(process.execPath, ['node_modules/@tauri-apps/cli/tauri.js', 'icon', ...args, '-o', work])
}
for (const name of ['32x32.png', '128x128.png', '128x128@2x.png', 'icon.icns', 'icon.ico', 'icon.png']) {
  copyFileSync(join(work, name), join(out, name))
}
copyFileSync(join(work, '40x40.png'), join(out, 'tray.png'))
copyFileSync(join(work, '128x128.png'), 'public/watcher.png')
