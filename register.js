import { appId } from './bot.js'

const token = process.env.DISCORD_BOT_TOKEN
if (!token) throw new Error('Missing DISCORD_BOT_TOKEN')
const url = 'https://discord.com/api/v10/applications/' + appId + '/commands'
async function discord(method, path = '', body) {
  const res = await fetch(url + path, {
    method, headers: {Authorization: 'Bot ' + token, 'Content-Type': 'application/json'},
    body: JSON.stringify(body)
  })
  if (!res.ok) throw new Error('Discord HTTP ' + res.status)
  if (res.status !== 204) return res.json()
}
const command = {
  name: 'roast', description: 'Give a friend a playful public roast',
  options: [{type: 6, name: 'user', description: 'Who gets roasted?', required: true}]
}
const commands = await discord('GET')
const ask = commands.find(c => c.type === 1 && c.name === 'ask')
const roast = commands.find(c => c.type === 1 && c.name === 'roast')
const existing = roast ?? ask
const saved = existing ? await discord('PATCH', '/' + existing.id, command) : await discord('POST', '', command)
if (saved.name !== 'roast') throw new Error('Registration failed')
if (ask && roast) await discord('DELETE', '/' + ask.id)
console.log('Registered /roast')
