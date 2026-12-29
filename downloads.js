const releases = 'https://github.com/hobbychive/Watcher/releases'
const tagLabel = document.querySelector('#release-tag')
const latestLabel = tagLabel.textContent
const links = Array.from(document.querySelectorAll('[data-asset]'), link => ({
  link,
  fallback: link.href,
}))
const metadata = document.querySelector('script[type="application/ld+json"]')
const software = JSON.parse(metadata.textContent)
let lastCheck = 0

function showDownloads(tag, assets) {
  const version = tag.replace(/^v/, '')
  const names = {
    macos: `Watcher_${version}_universal.dmg`,
    windows: `Watcher_${version}_x64-setup.exe`,
    checksums: 'SHA256SUMS',
  }

  for (const { link } of links) {
    const name = names[link.dataset.asset]
    const url = `${releases}/download/${encodeURIComponent(tag)}/${name}`
    const uploaded = assets.some(asset => asset.state === 'uploaded' && asset.browser_download_url === url)
    link.href = uploaded ? url : `${releases}/latest`
  }
  tagLabel.textContent = tag
  metadata.textContent = JSON.stringify({ ...software, softwareVersion: version })
}

async function refreshDownloads() {
  // Recheck long-lived tabs when someone returns to the download section.
  if (Date.now() - lastCheck < 5 * 60 * 1000) return
  lastCheck = Date.now()
  // Never leave an old installer active while checking for a newer release.
  for (const { link, fallback } of links) link.href = fallback
  tagLabel.textContent = latestLabel
  metadata.textContent = JSON.stringify(software)

  try {
    const response = await fetch('https://api.github.com/repos/hobbychive/Watcher/releases/latest', {
      cache: 'no-store',
      referrerPolicy: 'no-referrer',
      signal: AbortSignal.timeout(8000),
    })
    if (!response.ok) return
    const { tag_name: tag, assets, draft, prerelease } = await response.json()
    if (draft || prerelease || !/^v?\d+\.\d+\.\d+$/.test(tag) || !Array.isArray(assets)) return
    showDownloads(tag, assets)
  } catch {
    // The static links still open GitHub's latest release if the API is unavailable.
  }
}

const downloads = document.querySelector('#download')
downloads.addEventListener('pointerenter', refreshDownloads)
downloads.addEventListener('focusin', refreshDownloads)
downloads.addEventListener('click', refreshDownloads)
window.addEventListener('pageshow', refreshDownloads)
window.addEventListener('focus', refreshDownloads)
refreshDownloads()
