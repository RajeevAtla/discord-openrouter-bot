export function slots(now, end) {
  const start = Math.floor(now / 30000) + 1
  return Array.from({length: Math.max(0, Math.ceil(end / 30000) - start)}, (_,i) => (start+i)*30000)
}

// One daily cron fills through the following day's 17:00 UTC boundary.
export function horizon(now) {
  const day = 86400000
  const today = Math.floor(now/day)*day
  return today + 17*3600000 + (now >= today + 15*3600000 ? day : 0)
}

export async function refresh(query) {
  const host = process.env.VERCEL_PROJECT_PRODUCTION_URL
  if (!host || !process.env.CRON_SECRET) throw new Error('Missing scheduler configuration')
  const res = await fetch('https://' + host + '/api/interactions?' + query, {
    headers: {Authorization: 'Bearer ' + process.env.CRON_SECRET.trim()},
    redirect: 'error', signal: AbortSignal.timeout(42000)
  })
  if (!res.ok || !(await res.json()).ok) throw new Error('Refresh failed HTTP ' + res.status)
}
