import test from 'node:test'
import assert from 'node:assert/strict'
import {slots,horizon} from './scheduler.js'

test('30 second UTC slots bridge consecutive daily cron windows',()=>{
  const early=Date.parse('2026-01-01T15:00:00Z')
  const late=Date.parse('2026-01-02T15:59:59Z')
  const first=slots(early,horizon(early))
  const second=slots(late,horizon(late))
  assert.ok(first.at(-1)>second[0])
  const all=[...new Set([...first,...second])]
  assert.equal(all[0],early+30000)
  assert.ok(all.every((t,i)=>!i || t-all[i-1]===30000))
  assert.ok(first.at(-1)-early<27*3600000)
})
import {enqueue,consume,authorized} from './scheduler.js'
test('only failed slots retry, preserving keys',async()=>{
  const sent=[]
  assert.equal(await enqueue([30000,60000],async(_,batch)=>{
    sent.push(batch.map(item=>item.idempotencyKey))
    return sent.length===1?[{status:'sent'},{status:'failed'}]:[{status:'duplicate'}]
  },async()=>{}),2)
  assert.deepEqual(sent,[['refresh-30000','refresh-60000'],['refresh-60000']])
  let count=0
  await assert.rejects(enqueue([30000],async()=>{count++;throw Error()},async()=>{}))
  assert.equal(count,4)
})
test('stale and duplicate jobs skip, failed jobs remain retryable',async()=>{
  let last
  const cache={get:async()=>last,set:async(_,v)=>{last=v}}
  const fail=async()=>{throw Error()}
  assert.equal(await consume(30000,cache,fail,120000),false)
  await assert.rejects(consume(30000,cache,fail,30000))
  assert.equal(await consume(30000,cache,async()=>{},30000),true)
  assert.equal(await consume(30000,cache,fail,31000),false)
})
test('dashboard and scheduler require authenticated GET',()=>{
  const previous=process.env.CRON_SECRET
  try{
    process.env.CRON_SECRET='test'
    const req=method=>new Request('https://example.org',{method,headers:{authorization:'Bearer test'}})
    assert.ok(authorized(req('GET')))
    assert.ok(!authorized(req('POST')))
    delete process.env.CRON_SECRET
    assert.ok(!authorized(req('GET')))
  }finally{if(previous===undefined)delete process.env.CRON_SECRET;else process.env.CRON_SECRET=previous}
})
