// Report-wide views. Edges and trace memberships come from the analysis.
const flows=(()=>{
 const root=el("section"),nav=el("button"),title=el("span"),style=el("style");
 root.hidden=true;nav.dataset.tab=root.id="flows";title.dataset.t="フロー|Flows";
 nav.append(icon("lanes"),title);document.querySelector('[data-tab="analysis"]').before(nav);
 $("analysis").before(root);
 style.textContent=`
 #flows .flow-tools{margin-bottom:12px}
 #flows .panel{margin-bottom:12px}
 #flows .flex>*,#flows .flow-grid>*{min-width:0}
 #flows select{max-width:100%}
 #flows p{margin:6px 0 12px}
 #flows .flow-grid{display:grid;grid-template-columns:minmax(0,2fr) minmax(280px,1fr);gap:14px}
 #flows .flow-scroll{overflow:auto}
 #flows .flow-map{position:relative;min-width:460px;background:radial-gradient(var(--grid) 1px,transparent 1px) 0 0/16px 16px}
 #flows .flow-map svg{position:absolute;inset:0;width:100%;height:100%}
 #flows .flow-map path{outline-offset:-3px;cursor:pointer;pointer-events:stroke}
 #flows .flow-map path:hover,#flows .flow-map path:focus-visible{stroke:var(--accent)}
 #flows .service-node{position:absolute;width:31%;height:50px;display:grid;align-content:center;justify-content:stretch;gap:0;text-align:left}
 #flows .service-node strong,#flows .service-node small,#flows .span-label{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
 #flows .route{width:100%;white-space:normal;text-align:left;justify-content:start;margin-bottom:4px}
 #flows .route-data{padding:8px 0;border-top:1px solid var(--stroke)}
 #flows .fall{min-width:650px}
 #flows .span-row{display:grid;width:100%;grid-template-columns:minmax(160px,29%) 1fr 115px;align-items:center;gap:12px;margin-top:2px;padding:6px 10px;text-align:left}
 #flows .span-label{display:grid;gap:1px}
 #flows .span-label>*{overflow:hidden;text-overflow:ellipsis}
 #flows .span-track{position:relative;height:25px;background:linear-gradient(90deg,var(--stroke) 1px,transparent 1px) 0 0/25% 100%}
 #flows .span-track i{position:absolute;top:5px;height:15px;min-width:3px;border-radius:3px;background:currentColor}
 #flows .span-track .estimate{border:1px dashed currentColor;background:color-mix(in srgb,currentColor 15%,transparent)}
 #flows .span-track .instant{width:9px;height:9px;top:8px;transform:translateX(-50%) rotate(45deg)}
 #flows .playback{width:100%;accent-color:var(--accent);padding:0;cursor:pointer}
 #flows .play-track{display:flex;gap:2px;height:72px;align-items:end;margin-top:12px}
 #flows .play-track div{flex:1;background:var(--note);border-radius:2px 2px 0 0}
 #flows .recent{display:grid;grid-template-columns:auto minmax(0,1fr);gap:10px;padding:8px 0;border-top:1px solid var(--stroke)}
 #flows .current{box-shadow:inset 3px 0 var(--accent);background:var(--card);padding-left:12px}
 @media(max-width:900px){#flows .flow-grid{grid-template-columns:minmax(0,1fr);gap:0}}
 `;
 document.head.append(style);
 function button(id,words,handler){
  const b=el("button","",words);if(id)b.id=id;b.onclick=handler;return b;
 }
 function input(tag,id,name){
  const n=el(tag);n.id=id;n.setAttribute("aria-label",name);return n;
 }
 function toolbar(node){
  const bar=el("div","flow-tools flex");node.append(bar);return bar;
 }
 function pages(node,total,position,size,move){
  if(total<=size)return;
  const bar=toolbar(node),back=button("",t("前へ","Previous"),()=>move(position-size)),next=button("",t("次へ","Next"),()=>move(position+size));
  back.disabled=!position;next.disabled=position+size>=total;
  bar.append(back,el("span","mono",num(position+1)+"–"+num(Math.min(total,position+size))+" / "+num(total)),next);
 }
 const name=e=>e.tags?.service||e.service||e.format;
 const traces=stats.traces||[],inv=stats.investigation||{},edges=inv.dependencies||[];
 const scope=r=>JSON.stringify([r.env,r.account,r.region]);
 const info=r=>"env "+value(r.env)+" · "+t("アカウント ","account ")+value(r.account)+(r.region?" · "+r.region:"");
 const menus=toolbar(root),body=el("div");root.append(body);
 let mode="map",partition=edges.length?scope(edges[0]):"",service="",routeIndex=0,mapPage=0;
 let trace=null,term="",fallPage=0;
 function select(key){
  stop();mode=key;menus.replaceChildren();body.replaceChildren();
  for(const [k,label] of [["map","サービスマップ|Service map"],["fall","ウォーターフォール|Waterfall"],["play","リプレイ|Replay"]]){
   const b=button("flow-"+k,tr(label),()=>select(k));b.setAttribute("aria-pressed",String(key===k));menus.append(b);
  }
  if(mode==="map")mapView();else if(mode==="fall")waterfall();else replay();
 }
 function openTrace(g){
  if($("detail").open)$("detail").close();
  mode="fall";trace=g;term="";fallPage=0;nav.click();root.scrollIntoView({block:"nearest"});
 }
 function findTrace(id){
  const e=byId.get(id);
  if(!e?.trace_id&&!e?.request_id)return;
  return traces.find(g=>g.field==="trace_id"&&g.id===e.trace_id&&g.ids.includes(id))||
   traces.find(g=>g.field==="request_id"&&g.id===e.request_id&&g.ids.includes(id));
 }
 const jump=el("div","flex");$("eventFields").after(jump);
 new MutationObserver(()=>{
  jump.replaceChildren();const g=findTrace(active?.id);
  if(g)jump.append(button("flowDetail",t("ウォーターフォールを見る","View waterfall"),()=>openTrace(g)));
 }).observe($("eventId"),{childList:true});
 function routesFor(list,key,focus){
  const routes=new Map();
  for(const r of list){
   if(scope(r)!==key||focus&&focus!==r.from&&focus!==r.to)continue;
   const id=JSON.stringify([r.from,r.to]);
   if(!routes.has(id))routes.set(id,{from:r.from,to:r.to,rows:[]});
   routes.get(id).rows.push(r);
  }
  return [...routes.values()];
 }
 function mapView(){
  body.replaceChildren();
  if(!edges.length){
   const box=panel(body,t("接続情報なし","No observed connections"),"server");
   box.append(el("p","muted",t("peer_service または Trace ID と親子の Span ID が必要です。時刻だけでは接続を推測しません。","Supply peer_service or trace and parent/child span IDs. Timing alone cannot identify connections.")));return;
  }
  const bar=toolbar(body),scopes=input("select","flowScope",t("環境とアカウント","Scope"));
  for(const [key,r] of new Map(edges.map(r=>[scope(r),r])))scopes.add(new Option(info(r),key));
  scopes.value=partition;
  scopes.onchange=()=>{partition=scopes.value;focus("")};
  function focus(s){service=s;routeIndex=mapPage=0;mapView()}
  const names=input("select","flowService",t("サービス","Service"));
  names.add(new Option(t("全サービス","All services"),""));
  for(const n of [...new Set(edges.filter(r=>scope(r)===partition).flatMap(r=>[r.from,r.to]))].sort())names.add(new Option(n,n));
  names.value=service;names.onchange=()=>focus(names.value);
  const all=routesFor(edges,partition,service),routes=all.slice(mapPage,mapPage+10);
  bar.append(scopes,names,el("span","chip",num(all.length)+t(" 経路"," routes")));
  body.append(el("p","muted",t("左が呼び出し元、右が接続先。サービスを選ぶと接続を絞り込み、線を選ぶと根拠を表示します。赤はエラー記録あり。方向だけでは障害原因を示しません。","From caller (left) to peer (right). Select a service to focus or a line for evidence. Red means observed errors. Direction does not establish causation.")));
  if(inv.totals?.dependencies>edges.length)body.append(el("p","yellow",t("集計の表示上限に達しています。","Dependency output was capped.")));
  pages(body,all.length,mapPage,10,n=>{mapPage=n;routeIndex=0;mapView()});
  const grid=el("div","flow-grid"),scroll=el("div","panel pad flow-scroll"),map=el("div","flow-map"),aside=el("div","panel pad");
  scroll.append(map);grid.append(scroll,aside);body.append(grid);
  const left=[...new Set(routes.map(r=>r.from))],right=[...new Set(routes.map(r=>r.to))];
  const height=Math.max(210,72*Math.max(left.length,right.length)),y=(side,n)=>(side.indexOf(n)+.5)*height/side.length;
  map.style.height=height+"px";
  const ns="http://www.w3.org/2000/svg",svg=document.createElementNS(ns,"svg");
  svg.setAttribute("viewBox","0 0 800 "+height);svg.setAttribute("preserveAspectRatio","none");map.append(svg);
  const risk=r=>r.rows.some(edge=>edge.errors>0);
  const lines=[],buttons=[];
  function inspect(i){
   routeIndex=i;
   buttons.forEach((b,j)=>{
    b.setAttribute("aria-pressed",String(i===j));
    lines[j].setAttribute("stroke-width",i===j?6:3);lines[j].style.opacity=i===j?"1":".5";
   });
   const active=routes[i];detailsBox.replaceChildren();
   for(const edge of active.rows){
    const item=el("div","route-data"),refs=el("div","flex");
    const cause=edge.basis==="peer_service"?t("明示された接続先","Reported peer"):t("親スパン一致","Matching parent span");
    item.append(el("strong","",cause),el("p",edge.errors?"red":"muted",num(edge.errors)+t(" エラー / "," errors / ")+num(edge.count)+t(" 記録"," observations")),refs);
    for(const id of edge.evidence)refs.append(ref(id));
    const group=edge.evidence.map(findTrace).find(Boolean);
    if(group)refs.append(button("",t("ウォーターフォール","Waterfall"),()=>openTrace(group)));
    detailsBox.append(item);
   }
  }
  const detailsBox=el("div");aside.append(el("h2","",t("経路の根拠","Route evidence")),el("p","muted",t("同じ通信が複数の根拠に現れることがあります。","Sources can describe the same call.")),detailsBox);
  for(const [i,r] of routes.entries()){
   const a=y(left,r.from),b=y(right,r.to),path=document.createElementNS(ns,"path"),caption=r.from+" → "+r.to;
   path.setAttribute("d","M248 "+a+" C400 "+a+" 400 "+b+" 552 "+b);
   path.setAttribute("stroke",risk(r)?"var(--error)":"var(--accent)");path.setAttribute("fill","none");
   path.setAttribute("aria-label",caption);path.setAttribute("role","button");path.setAttribute("tabindex","0");
   path.onclick=()=>inspect(i);path.onkeydown=e=>{if(["Enter"," "].includes(e.key)){e.preventDefault();inspect(i)}};
   svg.append(path);lines.push(path);
   const pick=button("",caption,()=>inspect(i));pick.className="route";
   if(risk(r))pick.prepend(el("strong","red","!"));
   aside.append(pick);buttons.push(pick);
  }
  for(const side of [left,right])for(const n of side){
   const node=button("","",()=>focus(service===n?"":n));node.className="service-node";node.title=n;
   node.style.top=(y(side,n)-25)+"px";node.style[side===left?"left":"right"]="0";
   node.setAttribute("aria-pressed",String(service===n));
   node.append(el("small","muted",side===left?t("呼び出し元","Caller"):t("接続先","Peer")),el("strong","",n));map.append(node);
  }
  inspect(routeIndex);
 }

 // Sub-millisecond offsets come from UTC strings, not floating epoch sums.
 function tree(group){
  const rows=group.ids.map(id=>byId.get(id)).filter(Boolean);
  const base=rows.find(e=>Number.isFinite(e.ms))?.ms??0;
  const items=[],owners=new Map(),parents=new Map();
  let left=Infinity,right=-Infinity;
  for(const e of rows){
   const fraction=(e.utc?.match(/\.(\d+)/)?.[1]||"").padEnd(9,"0").slice(3,9);
   const start=Number.isFinite(e.ms)?e.ms-base+Number(fraction)*1e-6:null;
   const duration=Number.isFinite(e.latency_ms)&&e.latency_ms>=0?e.latency_ms:null;
   if(start!=null){left=Math.min(left,start);right=Math.max(right,start+(duration??0))}
   const span=e.tags?.span_id;
   const row={e,start,duration,children:[],span};
   items.push(row);
   if(span&&!/^(unknown|0+|-+)$/i.test(span))owners.set(span,owners.has(span)?null:row);
  }
  if(group.field==="trace_id"){
   for(const item of items){
    const parent=owners.get(item.e.metadata?.parent_span_id);
    if(parent&&parent!==item){parent.children.push(item);parents.set(item,parent)}
   }
  }
  const order=[],visited=new Set();
  // Components containing a cycle have no root. Show those rows flat.
  const queue=items.filter(row=>!parents.has(row)).map(row=>[row,0]).reverse();
  while(queue.length){
   const [item,depth]=queue.pop();
   if(visited.has(item))continue;
   visited.add(item);order.push({...item,depth});
   for(let i=item.children.length-1;i>=0;i--)queue.push([item.children[i],depth+1]);
  }
  for(const item of items)if(!visited.has(item))order.push({...item,depth:0});
  return {order,left:Number.isFinite(left)?left:0,width:Number.isFinite(right)?right-left:0};
 }
 function waterfall(){
  const bar=toolbar(body),search=input("input","fallSearch",t("識別子検索","Find ID")),select=input("select","fallSelect",t("トレース","Trace"));
  search.type="search";search.value=term;search.placeholder=t("識別子で検索","Search by ID");search.className="grow";
  const count=el("span","chip"),box=el("div");
  bar.append(search,count);select.style.width="100%";body.append(select,box);
  let choices=[];
  function choose(){
   const matches=traces.filter(g=>g.id.toLowerCase().includes(term.toLowerCase()));
   choices=matches.slice(0,500);
   if(!matches.includes(trace))trace=choices[0];
   if(trace&&!choices.includes(trace))choices.unshift(trace);
   select.replaceChildren(...choices.map((g,i)=>new Option((g.field==="trace_id"?"Trace":"Request")+" · "+g.id+" · "+info(g)+" · "+num(g.ids.length),i)));
   select.hidden=!trace;select.value=String(choices.indexOf(trace));count.textContent=num(choices.length)+" / "+num(matches.length);show();
  }
  function show(){
   box.replaceChildren();
   if(!trace){box.append(el("p","empty",t("該当する Trace ID や Request ID がありません。","No matching trace or request IDs.")));return}
   const {order,left,width}=tree(trace);
   box.append(el("p","mono",trace.id+" · "+info(trace)),el("p","muted",t(
    "実線はスパン、破線は記録時刻から応答時間を置いた目安、点は瞬間の記録です。字下げは同じトレース内で親 ID が一意の場合のみ。行を選ぶと元の記録を開きます。",
    "Solid bars show spans. Dashed bars project latency from observation time. Points mark single observations. Indentation requires a unique parent in the same trace. Select a row for evidence.")));
   pages(box,order.length,fallPage,40,n=>{fallPage=n;show()});
   const scroll=el("div","panel flow-scroll"),chart=el("div","fall");scroll.append(chart);box.append(scroll);
   const axis=el("div","span-row muted"),ticks=el("div","flex mono");
   ticks.style.justifyContent="space-between";
   for(const k of [0,.5,1])ticks.append(el("span","",num(width*k,6)));
   axis.append(el("strong","",t("サービス / イベント","Service / event")),ticks,el("span","","ms"));chart.append(axis);
   for(const {e,depth,start,duration,span} of order.slice(fallPage,fallPage+40)){
    const b=button("","",()=>details(e)),desc=el("span","span-label"),track=el("span","span-track");
    b.className="span-row";b.title=exact(e,true)+" · "+(e.message||e.kind);
    desc.style.paddingLeft=Math.min(depth*14,84)+"px";
    desc.append(el("strong",isError(e)?"red":"",(depth?"↳ ":"")+name(e)+" #"+e.id),el("small","muted",e.endpoint||e.message||e.kind));
    if(span)desc.append(el("small","mono",span));
    if(start!=null){
     const mark=el("i",isError(e)?"red":e.kind==="span"?"green":"blue");
     mark.style.left=(width?(start-left)*100/width:0)+"%";
     if(duration>0&&width>0){
      mark.style.width=duration*100/width+"%";if(e.kind!=="span")mark.classList.add("estimate");
     }else mark.classList.add("instant");
     track.append(mark);
    }else track.append(el("span","muted",t("時刻不明","Untimed")));
    const caption=el("span","span-label mono");
    caption.append(el("strong","",duration==null?"—":num(duration,6)+" ms"),el("small","muted",start==null?"—":"+"+num(start-left,6)+" ms"));
    b.append(desc,track,caption);chart.append(b);
   }
  }
  search.oninput=()=>{term=search.value.trim();fallPage=0;choose()};
  select.onchange=()=>{trace=choices[+select.value];fallPage=0;show()};
  choose();
 }
 let timer=null,cursor=0,speed=0,full=false;
 function stop(){
  if(timer!==null)clearInterval(timer);
  timer=null;
  if($("flowPlay"))$("flowPlay").textContent=t("再生","Play");
 }
 const onset=Date.parse(stats.start),recovery=Date.parse(stats.end);
 function replay(){
  const bounded=Number.isFinite(onset)&&!full;
  const rows=bounded?allTimed.filter(e=>e.ms>=onset&&(!Number.isFinite(recovery)||e.ms<=recovery)):allTimed;
  const bar=toolbar(body),interval=input("select","flowPeriod",t("再生区間","Replay interval"));
  if(Number.isFinite(onset))interval.add(new Option(t("推定障害期間","Estimated incident"),"incident"));
  interval.add(new Option(t("全期間","Full report"),"all"));interval.value=bounded?"incident":"all";
  interval.onchange=()=>{full=interval.value==="all";cursor=0;select("play")};bar.append(interval);
  body.append(el("p","muted",t("推定発生 ","Estimated onset ")+date(onset)+t(" · 推定復旧 "," · Estimated recovery ")+date(recovery)+" "+tz+
   t(" · 時刻不明の記録は再生対象外です。"," · Untimed records are excluded.")));
  if(!rows.length){body.append(el("p","empty",t("この区間に記録がありません。","No timed evidence in this window.")));return}
  const count=rows.length,rate=input("select","flowSpeed",t("再生速度","Playback speed"));
  rate.add(new Option(t("毎秒 2 件","2 events/s"),0));for(const k of [1,10,60,600])rate.add(new Option(k+"×",k));rate.value=String(speed);
  const play=button("flowPlay",t("再生","Play"),toggle),prev=button("flowPrev","−1",()=>seek(cursor-1)),next=button("flowNext","+1",()=>seek(cursor+1));
  bar.append(play,rate,prev,next);
  const panelRoot=el("div","panel pad"),strip=el("div","play-track"),slider=input("input","flowCursor",t("現在の記録","Current event"));
  slider.type="range";slider.className="playback";slider.min=0;slider.max=count-1;slider.step=1;
  const clock=el("div","flex"),grid=el("div","flow-grid"),feed=panel(grid,t("直近の記録","Latest events"),"trail"),milestones=panel(grid,t("節目へ移動","Jump to a milestone"),"clock");
  const items=el("div");feed.append(items);
  panelRoot.append(clock,strip,slider,el("small","muted",t("記録順 · 赤はエラーを含む区間、薄色はこれから再生する区間","Event order · Red includes errors. Faded bars are ahead of the cursor.")));
  body.append(panelRoot,grid);
  const errors=new Uint32Array(count+1),changes=new Uint32Array(count+1),important=[];
  for(const [i,e] of rows.entries()){
   errors[i+1]=errors[i]+Number(isError(e));changes[i+1]=changes[i]+Number(isChange(e));
   if(isError(e)||isChange(e)||e.manual)important.push(i);
  }
  const bands=Math.min(70,count);
  for(let i=0;i<bands;i++){
   const a=Math.floor(i*count/bands),b=Math.floor((i+1)*count/bands);
   const n=errors[b]-errors[a],block=el("div");block.style.height=(20+80*n/(b-a))+"%";
   if(n)block.style.background="var(--error)";strip.append(block);
  }
  for(const [key,label] of [["start","推定発生|Onset"],["detected","検知|Detection"],["recognized","認知|Recognition"],["response_started","対応開始|Response"],["end","推定復旧|Estimated recovery"],["recovery_confirmed","復旧確認|Confirmed recovery"]]){
   const ms=Date.parse(stats[key]);if(!Number.isFinite(ms))continue;
   const entry=el("div","recent"),b=button("",tr(label),()=>seek(index));
   const index=rows.findIndex(e=>e.ms>=ms);b.disabled=index<0||ms<rows[0].ms;
   const field=el("div","mono",date(ms)+" ");
   if(byId.has(stats.evidence?.[key]))field.append(ref(stats.evidence[key]));
   entry.append(b,field);milestones.append(entry);
  }
  const jump=button("flowSkip",t("次のエラー・変更・手動記録","Next error, change or manual event"),()=>seek(important.find(i=>i>cursor)));
  milestones.append(jump);
  let anchor=0,started=0;
  function draw(){
   const current=rows[cursor];
   slider.value=String(cursor);prev.disabled=cursor===0;next.disabled=cursor===count-1;
   play.disabled=slider.disabled=count<2;jump.disabled=!(important.at(-1)>cursor);
   clock.replaceChildren(el("strong","mono",exact(current,true)+" "+tz),el("span","chip",num(cursor+1)+" / "+num(count)),
    el("strong","red",num(errors[cursor+1])+t(" エラー"," errors")),el("strong","purple",num(changes[cursor+1])+t(" 変更"," changes")));
   for(let i=0;i<bands;i++)strip.children[i].style.opacity=Math.floor(i*count/bands)<=cursor?"1":".22";
   items.replaceChildren();
   for(let i=cursor;i>=Math.max(cursor-7,0);i--){
    const e=rows[i],row=el("div","recent"+(i===cursor?" current":"")),message=el("div");
    message.append(el("strong",category(e),exact(e)+" · "+name(e)+" · "+e.kind),el("div","",String(e.message||e.endpoint||"").slice(0,200)));
    row.append(ref(e.id),message);items.append(row);
   }
  }
  function seek(n){stop();cursor=clamp(n,0,count-1);draw()}
  function toggle(){
   if(timer!==null){stop();return}
   if(cursor===count-1)seek(0);
   anchor=rows[cursor].ms;started=performance.now();play.textContent=t("一時停止","Pause");
   timer=setInterval(()=>{
    if(root.hidden||$("detail").open||document.hidden){stop();return}
    const previous=cursor,now=anchor+(performance.now()-started)*speed;
    if(!speed)cursor++;else while(cursor<count-1&&rows[cursor+1].ms<=now)cursor++;
    if(previous!==cursor)draw();
    if(cursor===count-1)stop();
   },speed?150:500);
  }
  slider.oninput=()=>seek(+slider.value);
  rate.onchange=()=>{const running=timer!==null;stop();speed=+rate.value;if(running)toggle()};
  seek(cursor);
 }
 nav.addEventListener("click",()=>select(mode));
 document.querySelector(".tabs").addEventListener("click",e=>{if(e.target.closest("[data-tab]")!==nav)stop()});
 document.addEventListener("visibilitychange",()=>{if(document.hidden)stop()});
 for(const id of ["language","zone","precision"])$(id).addEventListener("change",()=>{if(!root.hidden)select(mode)});
 return {routesFor,tree};
})();
