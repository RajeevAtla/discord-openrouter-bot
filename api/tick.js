import {handleCallback} from '@vercel/queue'
import {getCache} from '@vercel/functions'
import {consume,refresh} from '../scheduler.js'

export default {
  fetch: handleCallback(async ({at})=>{
    if(await consume(at,getCache(),refresh)) console.log('Story refresh completed',new Date(at).toISOString())
  })
}
