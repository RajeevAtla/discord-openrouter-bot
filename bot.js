import { createPublicKey, verify } from 'node:crypto'

export const appId = '1582535389355315387'
export const publicKey = createPublicKey({
  key: Buffer.from('302a300506032b6570032100' +
    '38a68aa928c600231c2b6da80a4a5d971afb1e8db4f58377884e12207c0b5adb', 'hex'),
  format: 'der', type: 'spki'
})

export async function handle(request, schedule, key = publicKey) {
  if (request.method !== 'POST') return new Response(null, { status: 405 })
  const timestamp = request.headers.get('x-signature-timestamp') || ''
  const signature = request.headers.get('x-signature-ed25519') || ''
  const raw = Buffer.from(await request.arrayBuffer())
  if (!/^\d+$/.test(timestamp) || Math.abs(Date.now()/1000 - Number(timestamp)) > 300 ||
      !/^[a-f0-9]{128}$/i.test(signature) ||
      !verify(null, Buffer.concat([Buffer.from(timestamp), raw]), key, Buffer.from(signature, 'hex'))) {
    return new Response('Invalid signature', { status: 401 })
  }
  const event = JSON.parse(raw.toString())
  if (event.type === 1) return Response.json({type: 1})
  const prompt = event.data?.options?.find(o => o.name === 'prompt')?.value
  if (event.application_id !== appId || event.type !== 2 || event.data.name !== 'ask' ||
      typeof prompt !== 'string' || !prompt.trim() || prompt.length > 2000) {
    return Response.json({type: 4, data: {flags: 64, content: 'Use /ask with a question up to 2,000 characters.'}})
  }
  schedule(reply(event.token, prompt))
  return Response.json({type: 5, data: {flags: 64}})
}

export async function answer(prompt, apiKey, send = fetch) {
  if (!apiKey) return 'The bot owner needs to configure OpenRouter.'
  try {
    const res = await send('https://openrouter.ai/api/v1/chat/completions', {
      method: 'POST', signal: AbortSignal.timeout(45000),
      headers: {'Content-Type': 'application/json', Authorization: 'Bearer ' + apiKey},
      body: JSON.stringify({
        model: 'openrouter/free',
        provider: {max_price: {prompt: 0, completion: 0, request: 0}},
        max_tokens: 800,
        messages: [
          {role: 'system', content: 'Answer concisely in Discord Markdown under 1900 characters.'},
          {role: 'user', content: prompt}
        ]
      })
    })
    if (res.ok) {
      const content = (await res.json()).choices?.[0]?.message?.content?.trim()
      if (content) return content.length > 2000 ? content.slice(0,1999).replace(/[\uD800-\uDBFF]$/, '') + '…' : content
    } else console.error('OpenRouter HTTP', res.status)
  } catch { console.error('OpenRouter request failed') }
  return 'No free model could answer right now. Please try again later.'
}

async function reply(token, prompt) {
  const content = await answer(prompt, process.env.OPENROUTER_API_KEY)
  try {
    const res = await fetch('https://discord.com/api/v10/webhooks/' + appId + '/' + encodeURIComponent(token) + '/messages/@original', {
      method: 'PATCH', signal: AbortSignal.timeout(8000),
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({content, allowed_mentions: {parse: []}})
    })
    if (!res.ok) console.error('Discord HTTP', res.status)
  } catch { console.error('Discord reply failed') }
}
