import {sendBatch} from '@vercel/queue'
import {slots, horizon, refresh} from '../scheduler.js'

export default {
  async fetch(req) {
    const secret = process.env.CRON_SECRET?.trim()
    if (req.method !== 'GET' || !secret || req.headers.get('authorization') !== 'Bearer ' + secret)
      return new Response(null,{status:401})
    const now = Date.now()
    const test = new URL(req.url).searchParams.has('test')
    const times = slots(now, test ? now+91000 : horizon(now))
    let scheduled = 0
    for (let i=0; i<times.length; i+=100) {
      const batch = times.slice(i,i+100).map(at=>({
        payload:{at}, idempotencyKey:'refresh-'+at,
        delaySeconds:Math.max(0,Math.ceil((at-Date.now())/1000)),
        retentionSeconds: 27*3600
      }))
      const results = await sendBatch('story-refresh',batch)
      scheduled += results.filter(r=>r.status!=='failed').length
    }
    await refresh('mentions=1')
    return Response.json({scheduled,expected:times.length},{status:scheduled===times.length?200:502})
  }
}
