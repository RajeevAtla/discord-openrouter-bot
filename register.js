import { appId } from './bot.js'

const token = process.env.DISCORD_BOT_TOKEN
if (!token) throw new Error('Missing DISCORD_BOT_TOKEN')
const res = await fetch('https://discord.com/api/v10/applications/' + appId + '/commands', {
  method: 'POST',
  headers: {Authorization: 'Bot ' + token, 'Content-Type': 'application/json'},
  body: JSON.stringify({
    name: 'ask', description: 'Ask a free AI model. Your question goes to OpenRouter.',
    options: [{type: 3, name: 'prompt', description: 'Your question', required: true, max_length: 2000}]
  })
})
if (!res.ok) throw new Error('Discord HTTP ' + res.status)
console.log('Registered /ask')
