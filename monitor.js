import {get,put} from '@vercel/blob'
import {getCache} from '@vercel/functions'
import {sendBatch} from '@vercel/queue'
import {slots,horizon,refresh,enqueue} from './scheduler.js'
const path='operations/schedule-v1.json'
export async function checkpoint(){
  const entry=await get(path,{access:'private',useCache:false})
  if(!entry)return {}
  if(entry.statusCode!==200)throw new Error('Checkpoint unavailable')
  return new Response(entry.stream).json()
}
async function save(value){
  await put(path,JSON.stringify(value),{access:'private',contentType:'application/json',allowOverwrite:true,addRandomSuffix:false})
}
export async function health(){
  const [record,beat]=await Promise.all([checkpoint(),getCache().get('story-last')])
  const now=Date.now()
  const age=beat?Math.round((now-beat.success)/1000):null
  return {...record,lastSuccess:beat?.success??null,ageSeconds:age,
    stale:age===null||age>90,covered:record.until>now+3600000}
}
export async function replenish(mode){
  const now=Date.now()
  if(mode==='test') {
    const times=slots(now,now+91000)
    return {scheduled:await enqueue(times,sendBatch),expected:times.length}
  }
  const current=await health()
  const end=horizon(now)
  const repair=mode==='repair'||(mode==='watch'&&current.stale)
  if(mode==='watch'&&current.stale)console.error('ALERT stale story refresh')
  const start=repair?now:Math.max(now,(current.until||0)-30000)
  const times=slots(start,end)
  let scheduled=0
  if(times.length){
    scheduled=await enqueue(times,sendBatch)
    await save({until:end,seeded:Date.now(),reconciled:current.reconciled||0})
  }
  if(mode==='daily'||repair||!current.reconciled||now-current.reconciled>72000000){
    await reconcile(now,0)
  }
  return {scheduled,expected:times.length,until:Math.max(end,current.until||0)}
}

// Keep scans independent of the cron request lifetime. The Rust index and
// cursor commit together, so a redelivery can safely advance the scan.
export async function reconcile(started,step){
  const record=await checkpoint()
  if(record.reconciled>=started)return
  if(Date.now()-started>3600000||step>=100){
    console.error('Reconciliation budget exhausted, watchdog will resume')
    return
  }
  const result=await refresh('mentions=1')
  if(!result.more){
    await save({...await checkpoint(),reconciled:Date.now()})
    return
  }
  const [sent]=await sendBatch('story-refresh',[{
    payload:{started,step:step+1},idempotencyKey:'scan-'+started+'-'+(step+1),
    delaySeconds:10,retentionSeconds:3600
  }])
  if(!sent||sent.status==='failed')throw new Error('Failed to queue next scan batch')
}
