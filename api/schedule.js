import {authorized} from '../scheduler.js'
import {replenish} from '../monitor.js'
export default {async fetch(req){
  if(!authorized(req))return new Response(null,{status:401})
  const q=new URL(req.url).searchParams
  return Response.json(await replenish(q.has('test')?'test':q.has('repair')?'repair':'daily'))
}}
