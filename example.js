const hourSelect = document.querySelector('#return-hour')
const ko = document.documentElement.lang === 'ko'
const clock = hour =>
  ko
    ? (hour < 12 ? '오전 ' : '오후 ') + (hour % 12 || 12) + '시'
    : (hour % 12 || 12) + (hour < 12 ? ' AM' : ' PM')
function compareWindows() {
  const idle = Number(hourSelect.value)
  const start = 9
  const duration = 5
  const gap = document.querySelector('#delay')
  const chart = document.querySelector('#times')
  chart.style.setProperty('--window', (duration * 100) / (duration + idle) + '%')
  document.querySelector('#send-at').textContent = clock(start + idle)
  document.querySelector('#reset-at').textContent = clock(start + idle + duration)
  gap.textContent = ko ? idle + '시간' : idle + 'h'
  const label = document.createElement('span')
  label.textContent = ko ? ' 공백' : ' idle'
  if (idle > 1) gap.append(label)
  const earlier = document.querySelector('#benefit strong')
  earlier.textContent = ko ? idle + '시간' : idle + (idle === 1 ? ' hour earlier.' : ' hours earlier.')
}
hourSelect.disabled = false
hourSelect.addEventListener('change', compareWindows)
compareWindows()
