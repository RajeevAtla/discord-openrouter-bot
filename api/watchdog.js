import {authorized} from '../scheduler.js'
import {replenish} from '../monitor.js'
export default {async fetch(req){
  if(!authorized(req))return new Response(null,{status:401})
  return Response.json(await replenish('watch'))
}}
