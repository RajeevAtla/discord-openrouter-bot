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
