import {reconcile} from '../monitor.js'
import {handleCallback} from '@vercel/queue'
import {getCache} from '@vercel/functions'
import {consume,refresh} from '../scheduler.js'

export default {
  fetch: handleCallback(async ({at,started,step})=>{
    if(Number.isSafeInteger(started)&&Number.isSafeInteger(step))return reconcile(started,step)
    if(await consume(at,getCache(),refresh)) console.log('Story refresh completed',new Date(at).toISOString())
  })
}
