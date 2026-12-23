import {cleanup,computed,Image,Scroll,signal,Text,View} from "nsh";
import {Button} from "nsh/base";
import type {Card,Studio} from "huige-native";
import {Action,glassIslandStyle,LAYOUT,mutedTextStyle,pageTitleStyle,panelStyle,row,sectionTitleStyle,Segmented,TextField,type ThemePalette} from "./ui";
import {day,duration,outcome,scopeRanks,searchWorks,series,stamp,total,weights,type Activity,type Call,type Entry,type Work} from "./activity";

const tabs=["数据概览","画风统计","调用记录","费用分析","Agent 记录"];
const periods=["全部","今天","近 7 天","近 30 天","自定义"];
export function CallCenter(props:{studio:Studio;theme:ThemePalette;back:()=>void;
  preview:(card:Card,restore:boolean)=>void;apply:(style:string)=>void}) {
  const t=props.theme;
  const tab=signal(0),period=signal("全部"),from=signal(day(Date.now())),to=signal(day(Date.now()));
  const snapshot=signal<Activity|null>(null),notice=signal("正在读取本地记录…");
  const mode=signal("画师"),filter=signal(""),weight=signal(""),search=signal(""),fav=signal(false);
  const page=signal(0),rankPage=signal(0),model=signal("");
  const group={...row,gap:7,flexWrap:"wrap" as const};
  const panel={...panelStyle(t),gap:10};
  const hint=mutedTextStyle(t);
  const title=sectionTitleStyle(t);
  let alive=true,serial=0;
  cleanup(()=>{alive=false});
  async function refresh(){
    const token=++serial;
    try {
      const data:Activity=JSON.parse(await props.studio.activity());
      if(alive && token===serial){snapshot.set(data);notice.set("");}
    } catch {if(alive)notice.set("读取本地记录失败，请刷新重试");}
  }
  void refresh();
  function reset(){page.set(0);rankPage.set(0);filter.set("");weight.set("");model.set("");}
  const range=computed(()=>{
    const d=new Date();
    const days=period()==="今天"?1:period()==="近 7 天"?7:30;
    if(period()==="自定义")return [from(),to()];
    const end=day(d.getTime());d.setDate(d.getDate()-days+1);
    return [day(d.getTime()),end];
  });
  const valid=(s:string)=>/^\d{4}-\d\d-\d\d$/.test(s) && day(new Date(s+"T12:00:00").getTime())===s;
  function within(time:number|null){
    if(period()==="全部")return true;
    const [lo,hi]=range();
    return time!=null && day(time)>=lo && day(time)<=hi;
  }
  const calls=computed(()=>snapshot()?.images.filter(c=>within(c.time))??[]);
  const agents=computed(()=>snapshot()?.agents.filter(a=>within(a.time))??[]);
  const all=computed(()=>snapshot()?.images.flatMap(call=>call.works.map(work=>({work,call})))??[]);
  const dateMask=computed(()=>period()==="全部"?null:Uint8Array.from(all(),e=>Number(within(e.call.time))));
  const entries=computed(()=>searchWorks(all(),[],dateMask(),""));
  const artistsByDate=computed(()=>scopeRanks(snapshot()?.styles.single??[],dateMask()));
  const groupsByDate=computed(()=>scopeRanks(snapshot()?.styles.groups??[],dateMask()));
  const mask=computed(()=>{
    const dates=dateMask();
    return fav()?Uint8Array.from(all(),(e,i)=>Number(!!e.work.mark?.fav&&(!dates||!!dates[i]))):dates;
  });
  const ranking=computed(()=>scopeRanks(mode()==="组合"?groupsByDate():artistsByDate(),fav()?mask():null));
  const query=computed(()=>search().trim().toLowerCase());
  const options=computed(()=>query()?ranking().filter(([name])=>name.includes(query())):ranking());
  const selected=computed(()=>{
    const name=filter();
    if(!name)return searchWorks(all(),artistsByDate(),mask(),query());
    const ids=ranking().find(([key])=>key===name)?.[1]??[];
    const works=all();
    return ids.map(i=>works[i]);
  });
  const distribution=computed(()=>filter()&&mode()==="画师"?weights(selected(),filter()):[]);
  const matches=computed(()=>weight()?selected().filter(e=>e.call.artists.some(a=>
    a.name===filter()&&Number(a.weight.toFixed(4)).toString()===weight())):selected());
  const count=computed(()=>fav()?entries().filter(e=>e.work.mark?.fav).length:entries().length);
  function action(label:string,press:()=>void,selected=false,disabled=false){
    return <Action theme={t} compact bordered selected={selected} disabled={disabled} label={label} onPress={press}/>;
  }
  function chip(label:string,value:string|number,sub:string){
    return <View style={{...panel,flex:1,minWidth:134,gap:5}}>
      <Text style={hint}>{label}</Text><Text style={{fontSize:21,fontWeight:600,color:t.purple}}>{String(value)}</Text>
      <Text style={hint}>{sub}</Text>
    </View>;
  }
  function pager(n:number,size:number,rank=false){
    const p=rank?rankPage:page;
    if(n<=size)return null;
    return <View style={{...group,justifyContent:"center"}}>
      {action("上一页",()=>p.update(i=>i-1),false,p()===0)}
      <Text style={hint}>{(p()+1)+" / "+Math.ceil(n/size)}</Text>
      {action("下一页",()=>p.update(i=>i+1),false,(p()+1)*size>=n)}
    </View>;
  }
  function bars(data:[string,number][],denominator:number){
    return data.map(([name,n])=><View style={{gap:5}}>
      <View style={{...row,justifyContent:"space-between"}}>
        <Text style={{...hint,color:t.ink,flex:1}}>{name}</Text>
        <Text style={{...hint,color:t.purple}}>{n+" · "+Math.round(n*100/denominator)+"%"}</Text>
      </View>
      <View style={{height:6,backgroundColor:t.segTrack,borderRadius:4}}>
        <View style={{height:6,width:`${100*n/denominator}%`,backgroundColor:t.purple,borderRadius:4}}/>
      </View>
    </View>);
  }
  function overview(){
    const data=calls(),works=entries();
    const saved=data.filter(c=>c.works.length).length;
    const measured=data.flatMap(c=>c.ms==null?[]:[c.ms]);
    const artists=artistsByDate();
    const units=series(data.filter(c=>c.paid!=null),c=>c.unit);
    const settled=units.map(([unit])=>total(data.filter(c=>c.paid!=null && c.unit===unit).map(c=>c.paid!))+" "+unit);
    const counts=new Map(series(works.filter(e=>e.call.time!=null),e=>day(e.call.time!)));
    const days=[...counts.keys()].sort();
    const end=period()==="全部"?days.at(-1):range()[1];
    const begin=period()==="全部"?days[0]:range()[0];
    const points:{date:string;n:number}[]=[];
    if(end && begin){
      const d=new Date(end+"T12:00:00");
      for(let i=0;i<30 && day(d.getTime())>=begin;i++,d.setDate(d.getDate()-1)){
        const date=day(d.getTime());points.unshift({date,n:counts.get(date)??0});
      }
    }
    const max=Math.max(1,...points.map(p=>p.n));
    return <View style={{gap:12}}>
      <View style={group}>
        {chip("已保存作品",works.length,"今天 "+works.filter(e=>e.call.time && day(e.call.time)===day(Date.now())).length+" 张")}
        {chip("出图率",data.length?Math.round(saved*100/data.length)+"%":"—",saved+" 次有作品 / "+data.length+" 条记录")}
        {chip("平均请求耗时",measured.length?duration(measured.reduce((a,b)=>a+b,0)/measured.length):"—",measured.length+" 次有耗时记录")}
        {chip("使用画师",artists.length,groupsByDate().length+" 种画师组合")}
      </View>
      <View style={{...group,justifyContent:"space-between"}}>
        <Text style={{...hint,flex:1}}>{"已核实费用  "+(settled.join("  /  ")||"暂无结算记录")+"    ·    待核对 "+data.filter(c=>c.state===1).length+" 条"}</Text>
        {action("费用明细",()=>{page.set(0);tab.set(3)})}
      </View>
      <View style={{...row,alignItems:"stretch",gap:12}}>
        <View style={{...panel,flex:1.4}}>
          <Text style={title}>生图趋势</Text>
          {points.length?<View style={{gap:8}}>
            <View style={{...row,alignItems:"flex-end",height:108,gap:3}}>
              {points.map(p=><View style={{flex:1,alignItems:"center",justifyContent:"flex-end",gap:3}}>
                {p.n?<Text style={{fontSize:10,color:t.purple}}>{String(p.n)}</Text>:null}
                <View style={{width:"85%",maxWidth:42,height:p.n?Math.max(3,p.n/max*84):1,borderRadius:4,backgroundColor:p.n?t.purple:t.edge}}/>
              </View>)}
            </View>
            <Text style={hint}>{points[0].date+" 至 "+points[points.length-1].date+" · 每日保存张数，最多展示 30 天"}</Text>
          </View>:<Text style={hint}>暂无带日期的作品</Text>}
        </View>
        <View style={{...panel,flex:1}}>
          <Text style={title}>作品模型占比</Text>
          {works.length?bars(series(works,e=>e.call.model),works.length):<Text style={hint}>暂无作品</Text>}
        </View>
      </View>
      <View style={{...row,alignItems:"flex-start",gap:12}}>
        <View style={{...panel,flex:1}}>
          <View style={{...row,justifyContent:"space-between"}}>
            <Text style={title}>常用画师</Text>{action("全部画风",()=>{reset();fav.set(false);search.set("");mode.set("画师");tab.set(1);})}
          </View>
          {artists.length?artists.slice(0,5).map(([a,ids])=><View style={{...row,justifyContent:"space-between"}}>
            {action(a,()=>{reset();fav.set(false);search.set("");mode.set("画师");filter.set(a);tab.set(1);})}
            <Text style={hint}>{ids.length+" 张"}</Text>
          </View>):<Text style={hint}>暂无含独立画师标签的作品</Text>}
        </View>
        <View style={{...panel,flex:1.4}}>
          <Text style={title}>最近生成</Text>
          {data.length?data.slice(0,5).map(c=><View style={group}><Text style={{...hint,flex:1}}>{stamp(c.time)+" · "+c.model}</Text>
            <Text style={{...hint,color:c.works.length?t.ok:t.muted}}>{outcome(c)}</Text></View>):<Text style={hint}>暂无生图记录</Text>}
        </View>
      </View>
    </View>;
  }
  function artCard(entry:Entry){
    const {work,call}=entry;
    const card=signal<Card|null>(null);
    const fail=signal(false);
    const mark=signal(work.mark??{fav:false,stars:0,version:"0"});
    const saving=signal(false);
    let visible=true;
    cleanup(()=>{visible=false});
    void props.studio.workPreview(work.id).then(c=>{if(visible)card.set(c)}).catch(()=>{if(visible)fail.set(true)});
    async function rate(favorite:boolean,stars:number){
      if(saving())return;
      saving.set(true);
      try{
        const version=await props.studio.rateWork(work.id,favorite,stars,mark().version);
        work.mark={fav:favorite,stars,version};
        if(visible)mark.set(work.mark);
        if(fav()&&!favorite){page.set(0);void refresh();}
      } catch {notice.set("收藏或评分未保存，请刷新后重试");}
      finally{if(visible)saving.set(false)}
    }
    const code=call.artists.map(a=>a.raw).join(", ");
    return <View style={{...panel,gap:8}}>
      <View style={{...row,alignItems:"flex-start",gap:12}}>
        <View style={{width:108,height:138,borderRadius:9,backgroundColor:t.inputBg,justifyContent:"center",alignItems:"center",overflow:"hidden"}}>
          {card()?.thumbnail?<Image src={card()!.thumbnail!} style={{width:"100%",height:"100%",objectFit:"contain"}}/>:
            <Text style={hint}>{fail()?"原图不可用":card()?"暂无缩略图":"读取中…"}</Text>}
        </View>
        <View style={{flex:1,gap:6}}>
          <Text style={title}>{call.model}</Text>
          <Text style={hint}>{stamp(call.time)+" · "+(card()?.detail??"")+(call.steps?" · "+call.steps+" 步":"")}</Text>
          <Text style={{fontSize:12,color:t.inkSoft,userSelect:"text"}}>{code||"无独立画师标签"}</Text>
          <View style={group}>
            {action("查看作品",()=>props.preview(card()!,false),false,!card())}
            {action("复用参数",()=>props.preview(card()!,true),false,!card())}
            {code?action("套用画师串",()=>props.apply(code)):null}
          </View>
        </View>
      </View>
      <View style={group}>
        {action(mark().fav?"已收藏":"收藏",()=>void rate(!mark().fav,mark().stars),mark().fav,saving())}
        <Text style={hint}>评分</Text>
        {[1,2,3,4,5].map(i=>action(String(i),()=>void rate(mark().fav,mark().stars===i?0:i),mark().stars===i,saving()))}
      </View>
    </View>;
  }
  function styles(){
    return <View style={{...row,alignItems:"flex-start",gap:12}}>
      <View style={{...panel,width:"34%"}}>
        <View style={group}>
          {["画师","组合"].map(k=>action(k,()=>{reset();mode.set(k)},mode()===k))}
          {action("只看收藏",()=>{reset();fav.update(v=>!v)},fav())}
        </View>
        <TextField theme={t} testID="artist-query" value={search()} placeholder="搜索画师…" accessibilityLabel="搜索历史画师" onChange={({value})=>{reset();search.set(value)}}/>
        {rankPanel}
      </View>
      {workPanel}
    </View>;
  }
  function rankPanel(){
    const groups=mode()==="组合",name=filter(),rows=options();
    const label=(k:string)=>groups?(JSON.parse(k) as string[]).join(" + "):k;
    return <View style={{gap:10}}>
        <Text style={hint}>{groups?"完整组合 · 忽略顺序和权重":"画师排行 · 每张作品仅计一次"}</Text>
        {action("全部作品",()=>{filter.set("");weight.set("");page.set(0);search.set("")},!name)}
        {rows.slice(rankPage()*10,rankPage()*10+10).map(([k,ids])=>
          <Button accessibilityLabel={label(k)} selected={name===k} onPress={()=>{filter.set(k);weight.set("");page.set(0)}}
            style={{padding:8,borderRadius:t.controlRadius,borderWidth:1,borderColor:name===k?t.purple:"transparent",gap:6,backgroundColor:name===k?t.tint:t.inputBg}}>
            <View style={{...row,gap:6}}>
              <Text style={{fontSize:12,color:name===k?t.purple:t.ink,flex:1}}>{label(k)}</Text>
              <Text style={{...hint,color:t.purple}}>{ids.length+" 张"}</Text>
            </View>
            <View style={{height:4,borderRadius:2,backgroundColor:t.segTrack}}>
              <View style={{width:`${100*ids.length/count()}%`,height:4,backgroundColor:t.purple,borderRadius:2}}/>
            </View>
          </Button>)}
        {!rows.length?<Text style={hint}>暂无匹配记录</Text>:null}
        {pager(rows.length,10,true)}
    </View>;
  }
  function workPanel(){
    const groups=mode()==="组合",name=filter(),found=matches(),dist=distribution();
    const label=(k:string)=>groups?(JSON.parse(k) as string[]).join(" + "):k;
    return <View style={{flex:1,gap:10}}>
        <View style={{...panel,gap:7}}>
          <Text style={title}>{(name?label(name):"关联作品")+" · "+found.length+" 张"}</Text>
          {dist.length?<View style={group}>
            <Text style={hint}>权重分布</Text>
            {dist.map(([k,n])=>action(k+"× · "+n+" 次",()=>{weight.set(weight()===k?"":k);page.set(0)},weight()===k))}
          </View>:null}
          <Text style={hint}>仅统计保存时正向提示词中可独立解析的 artist 标签。复用参数会打开临时草稿。</Text>
        </View>
        {found.slice(page()*6,page()*6+6).map(artCard)}
        {!found.length?<Text style={hint}>没有符合条件的作品</Text>:null}
        {pager(found.length,6)}
      </View>;
  }
  function records(){
    const data=calls().filter(c=>!model()||c.model===model());
    return <View style={{gap:9}}>
      <View style={group}>{action("全部模型",()=>{model.set("");page.set(0)},!model())}
        {series(calls(),c=>c.model).map(([k])=>action(k,()=>{model.set(k);page.set(0)},model()===k))}
      </View>
      {data.slice(page()*8,page()*8+8).map(c=><View style={panel}>
        <View style={{...row,justifyContent:"space-between"}}>
          <Text style={title}>{stamp(c.time)+" · "+c.model}</Text>
          <Text style={{fontSize:12,color:c.works.length?t.ok:t.muted}}>{outcome(c)}</Text>
        </View>
        <Text style={hint}>{[c.service,c.channel,duration(c.ms),c.steps?c.steps+" 步":"",c.width?c.width+" × "+c.height:"",c.id].filter(Boolean).join(" · ")}</Text>
        {c.error?<Text style={{fontSize:12,color:t.alert}}>{c.error}</Text>:null}
        {c.works.map(work=>artCard({call:c,work}))}
      </View>)}
      {!data.length?<Text style={hint}>暂无生图调用</Text>:null}
      {pager(data.length,8)}
    </View>;
  }
  function costs(){
    const by=new Map<string,Call[]>();
    for(const c of calls()){
      const key=[c.service,c.channel,c.model,c.unit].join(" · ");
      const values=by.get(key)??[];values.push(c);by.set(key,values);
    }
    return <View style={{gap:10}}>
      <Text style={hint}>仅汇总已核实的费用。待核对金额为单次预留上限之和，积分按账户分开，旧记录不推测渠道。</Text>
      {[...by].map(([k,v])=>{
        const paid=v.flatMap(c=>c.paid==null?[]:[c.paid]);
        const outstanding=v.filter(c=>c.state===0||c.state===1);
        return <View style={panel}>
          <Text style={title}>{k}</Text>
          <View style={group}>
            {chip("调用记录",v.length,"已结算 "+paid.length+" 条")}
            {chip("实际费用",paid.length?total(paid):"—",v[0].unit)}
            {chip("待核对上限",total(outstanding.map(c=>c.cap)),outstanding.length+" 条")}
          </View>
        </View>
      })}
      {!by.size?<Text style={hint}>暂无费用记录</Text>:null}
    </View>;
  }
  function agentLog(){
    const data=agents();
    const measured=data.flatMap(a=>a.tokens==null?[]:[a.tokens]);
    return <View style={{gap:9}}>
      <View style={group}>
        {chip("创作任务",data.length,"按用户发送次数")}
        {chip("工具调用请求",data.reduce((s,a)=>s+a.tools,0),"模型返回的工具请求")}
        {chip("Token",measured.length?measured.reduce((a,b)=>a+b,0):"—",measured.length+" 次有完整回执")}
      </View>
      <Text style={hint}>仅含本版本起的本地助手任务摘要，不保存聊天正文。工具请求不代表已执行修改。</Text>
      {data.slice(page()*12,page()*12+12).map(a=><View style={panel}>
        <Text style={title}>{a.model+" · "+a.result}</Text>
        <Text style={hint}>{stamp(a.time)+" · "+duration(a.ms)+" · "+a.tools+" 次工具请求 · "+(a.tokens??"未记录")+" Token"}</Text>
      </View>)}
      {pager(data.length,12)}
    </View>;
  }
  return <View style={{...glassIslandStyle(t,t.islandRadius,true),flex:1,marginTop:LAYOUT.topGap,marginHorizontal:LAYOUT.pageMargin,marginBottom:LAYOUT.pageMargin,padding:LAYOUT.pagePad,gap:12}}>
    <View style={{...group,justifyContent:"space-between"}}>
      <Text style={pageTitleStyle(t)}>调用中心</Text>
      <View style={group}>
        <Segmented theme={t} pill value={period()} items={periods.map(k=>({id:k,label:k}))} onChange={k=>{reset();period.set(k)}}/>
        {action("刷新",()=>{reset();void refresh()})}{action("返回工作台",props.back)}
      </View>
    </View>
    {period()==="自定义"?<View style={group}>
      <TextField theme={t} style={{width:130}} accessibilityLabel="开始日期" value={from()} onChange={({value})=>{reset();from.set(value)}}/>
      <Text style={hint}>至</Text>
      <TextField theme={t} style={{width:130}} accessibilityLabel="结束日期" value={to()} onChange={({value})=>{reset();to.set(value)}}/>
      <Text style={hint}>YYYY-MM-DD</Text>
    </View>:null}
    <View style={{alignSelf:"flex-start"}}>
      <Segmented theme={t} pill value={String(tab())} items={tabs.map((label,i)=>({id:String(i),label}))} onChange={v=>{tab.set(Number(v));page.set(0)}}/>
    </View>
    {notice()?<Text style={hint}>{notice()}</Text>:null}
    {()=>!snapshot()?null:period()==="自定义"&&(!valid(from())||!valid(to())||from()>to())?<Text style={hint}>请输入有效起止日期</Text>:
      <Scroll style={{flex:1}} contentStyle={{paddingBottom:10}}>
        {()=>[overview,styles,records,costs,agentLog][tab()]()}
      </Scroll>}
  </View>;
}
