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
  if (!res.ok) throw new Error('Refresh failed HTTP ' + res.status)
  const data = await res.json()
  if (query !== 'health=1' && !data.ok) throw new Error('Refresh did not complete')
  return data
}

export function authorized(req) {
  const secret = process.env.CRON_SECRET?.trim()
  return Boolean(secret && req.method === 'GET' && req.headers.get('authorization') === 'Bearer ' + secret)
}

export async function enqueue(times, send, sleep = ms => new Promise(r=>setTimeout(r,ms))) {
  let scheduled = 0
  for (let i=0; i<times.length; i+=100) {
    let pending = times.slice(i,i+100)
    for (let attempt=0; pending.length && attempt<4; attempt++) {
      if(attempt) await sleep(200*2**attempt)
      const batch=pending.map(at=>({
        payload:{at}, idempotencyKey:'refresh-'+at,
        delaySeconds:Math.max(0,Math.ceil((at-Date.now())/1000)),
        retentionSeconds:27*3600
      }))
      let results
      try {results=await send('story-refresh',batch)} catch {continue}
      const failed=pending.filter((_,j)=>!results[j] || results[j].status==='failed')
      scheduled+=pending.length-failed.length
      pending=failed
    }
    if(pending.length) throw new Error('Incomplete queue batch after retries')
  }
  return scheduled
}

export async function consume(at,cache,run,now=Date.now()){
  if(!Number.isSafeInteger(at)||at%30000||now-at>60000||at>now+5000)return false
  // A cache miss may replay an idempotent index merge, never the Discord command.
  let last
  try {last=await cache.get('story-last')}catch{console.warn('heartbeat read unavailable')}
  if(last?.slot>=at)return false
  await run('tick=2')
  try{await cache.set('story-last',{slot:at,success:Date.now()},{ttl:86400})}
  catch{console.error('heartbeat write unavailable')}
  return true
}
