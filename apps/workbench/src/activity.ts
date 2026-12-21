export type Mark={fav:boolean;stars:number;version:string};
export type Work={id:string;mark:Mark|null};
export type Artist={name:string;weight:number;raw:string};
export type Call={id:string;time:number|null;model:string;service:string;channel:string;state:number;ms:number|null;
  error:string|null;paid:string|null;cap:string;unit:string;artists:Artist[];works:Work[];width:number;height:number;steps:number};
export type Activity={images:Call[];agents:{time:number;model:string;ms:number;result:string;tools:number;tokens:number|null}[]};
export type Entry={work:Work;call:Call};
export const pad=(n:number)=>String(n).padStart(2,"0");
export function day(time:number){
  const d=new Date(time);
  return d.getFullYear()+"-"+pad(d.getMonth()+1)+"-"+pad(d.getDate());
}
export function stamp(time:number|null){
  if(time==null)return "时间未记录";
  const d=new Date(time);
  return day(time)+" "+pad(d.getHours())+":"+pad(d.getMinutes());
}
export function series<T>(items:T[],label:(item:T)=>string){
  const counts=new Map<string,number>();
  for(const item of items){
    const key=label(item);
    counts.set(key,(counts.get(key)??0)+1);
  }
  return [...counts].sort((a,b)=>b[1]-a[1]);
}
export function chain(call:Call){
  return [...new Set(call.artists.map(a=>a.name))].sort();
}
// Count works, not prompt occurrences. Preserve the original string for reuse.
export function ranks(entries:Entry[],groups:boolean){
  const counts=new Map<string,number>();
  for(const {call} of entries){
    const names=chain(call);
    const keys=groups?(names.length>1?[JSON.stringify(names)]:[]):names;
    for(const key of keys)counts.set(key,(counts.get(key)??0)+1);
  }
  return [...counts].sort((a,b)=>b[1]-a[1]);
}
export function weights(entries:Entry[],artist:string){
  return series(entries.flatMap(({call})=>call.artists.filter(a=>a.name===artist)),a=>Number(a.weight.toFixed(4)).toString());
}
export function duration(ms:number|null){
  return ms==null?"耗时未记录":(ms/1000).toFixed(2)+" s";
}
export function outcome(c:Call){
  if(c.works.length)return "已保存";
  if(c.error)return "未出图";
  return ["排队中","结果待核对","已结算","已取消","未发送"][c.state]??"未知";
}
export function total(values:string[]){
  return values.reduce((n,s)=>n+BigInt(s),BigInt(0)).toString();
}
