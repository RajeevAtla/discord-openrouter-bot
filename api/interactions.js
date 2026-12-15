import { waitUntil } from '@vercel/functions'
import { handle } from '../bot.js'

export default {
  fetch(request) { return handle(request, waitUntil) }
}
