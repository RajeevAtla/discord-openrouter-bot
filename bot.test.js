import test from 'node:test'
import assert from 'node:assert/strict'
import { generateKeyPairSync, sign } from 'node:crypto'
import { answer, handle, appId } from './bot.js'

const {publicKey, privateKey} = generateKeyPairSync('ed25519')
function request(event, tamper = false) {
  const body = JSON.stringify(event)
  const time = String(Math.floor(Date.now()/1000))
  return new Request('https://example.org', {method: 'POST', headers: {
    'x-signature-timestamp': time,
    'x-signature-ed25519': sign(null, Buffer.from(time + body), privateKey).toString('hex')
  }, body: body + (tamper ? ' ' : '')})
}

test('accept signed ping and reject modified bytes', async () => {
  const ping = {type: 1}
  assert.deepEqual(await (await handle(request(ping), null, publicKey)).json(), ping)
  assert.equal((await handle(request(ping,true), null, publicKey)).status, 401)
})

test('free models only, zero prices, Discord length limit', async () => {
  let payload
  const result = await answer('hi','test', async (_, init) => {
    payload = JSON.parse(init.body)
    return Response.json({choices:[{message:{content:'a'.repeat(2100)}}]})
  })
  assert.equal(payload.model, 'openrouter/free')
  assert.deepEqual(payload.provider.max_price, {prompt:0, completion:0, request:0})
  assert.equal(result.length, 2000)
})

test('no fallback after rate limit', async () => {
  let calls = 0
  assert.match(await answer('hi','test', async () => {
    calls++
    return new Response(null,{status:429})
  }), /try again/)
  assert.equal(calls, 1)
})

test('defer publicly and edit original without mentions', async t => {
  const original = process.env.OPENROUTER_API_KEY
  delete process.env.OPENROUTER_API_KEY
  t.after(() => { if (original) process.env.OPENROUTER_API_KEY = original })
  const send = t.mock.method(globalThis, 'fetch', async () => new Response())
  let task
  const res = await handle(request({type:2, application_id:appId, token:'fake',
    data:{name:'roast', options:[{name:'user', type:6, value:'123456789012345678'}]}}), p => task = p, publicKey)
  assert.deepEqual(await res.json(), {type:5})
  await task
  const [url, init] = send.mock.calls[0].arguments
  assert.ok(url.endsWith('/fake/messages/@original'))
  assert.ok(JSON.parse(init.body).content.startsWith('<@123456789012345678> '))
  assert.equal(init.method,'PATCH')
  assert.deepEqual(JSON.parse(init.body).allowed_mentions.parse, [])
})

test('reject legacy ask and intensity options', async () => {
  const user = {name:'user', type:6, value:'123456789012345678'}
  for (const data of [{name:'ask'}, {name:'roast',options:[user,{name:'intensity'}]}]) {
    const res = await handle(request({type:2, application_id:appId, data}), assert.fail, publicKey)
    assert.equal((await res.json()).data.flags, 64)
  }
})
