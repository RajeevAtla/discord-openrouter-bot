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
    const deadline=now+75000
    let complete=false
    for(let i=0;i<14 && Date.now()<deadline;i++){
      if(i)await new Promise(resolve=>setTimeout(resolve,5000))
      try{
        if(!(await refresh('mentions=1')).more){complete=true;break}
      }catch{console.warn('Reconciliation batch deferred')}
    }
    if(!complete)throw new Error('Reconciliation pending, cursor preserved')
    await save({until:Math.max(end,current.until||0),seeded:times.length?now:current.seeded,reconciled:Date.now()})
  }
  return {scheduled,expected:times.length,until:Math.max(end,current.until||0)}
}
