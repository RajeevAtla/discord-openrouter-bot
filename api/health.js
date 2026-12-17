import {getCache} from '@vercel/functions'
import {authorized,refresh} from '../scheduler.js'
import {health} from '../monitor.js'
export default {async fetch(req){
  if(!authorized(req))return new Response(null,{status:401})
  if(new URL(req.url).search==='?beat=1'){
    const success=Date.now()
    await getCache().set('story-last',{success,slot:Math.floor(success/30000)*30000},{ttl:86400})
    return new Response(null,{status:204})
  }
  const [scheduler,bot]=await Promise.all([health(),refresh('health=1')])
  return Response.json({scheduler,bot},{headers:{'cache-control':'private,no-store'}})
}}
