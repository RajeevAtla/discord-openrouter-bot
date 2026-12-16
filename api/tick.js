import {handleCallback} from '@vercel/queue'
import {refresh} from '../scheduler.js'

export default {
  fetch: handleCallback(async ({at})=>{
    if (!Number.isSafeInteger(at) || Date.now()-at>60000) return
    await refresh('tick=1')
    console.log('Story refresh completed',new Date(at).toISOString())
  })
}
