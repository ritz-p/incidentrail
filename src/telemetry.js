// Observations only. Do not impute missing values or merge label sets.
const telemetry=(()=>{
 const nav=el("button"),root=el("section","panel pad"),title=el("span");
 nav.dataset.tab=root.id="telemetry";root.hidden=true;title.dataset.t="時系列指標|Metrics";
 nav.append(icon("trend"),title);document.querySelector('[data-tab="analysis"]').before(nav);
 $("analysis").before(root);
 const style=el("style");
 style.textContent=`
 #telemetry .flex{margin-bottom:12px}
 #telemetry .flex>*{min-width:0}
 #telemetry select{max-width:100%;width:100%;margin-bottom:8px}
 #telemetry canvas{width:100%;height:220px;display:block;cursor:crosshair;margin-bottom:12px}
 #telemetry p{margin-bottom:10px}
 #telemetry .metric-link{display:grid;grid-template-columns:auto minmax(0,1fr);align-items:center;gap:12px;margin:8px 0}
 `;
 document.head.append(style);
 const heading=el("h2"),search=el("input","grow"),count=el("span","chip");
 search.type="search";search.id="metricSearch";
 const tools=el("div","flex");tools.append(heading,search,count);
 const choose=el("select"),label=el("p","mono"),plot=el("canvas"),axis=el("p","mono muted");
 choose.id="metricSeries";plot.id="metricPlot";
 const body=el("div"),point=el("div","flex"),nearbyRows=el("div"),note=el("p","muted");
 nearbyRows.id="metricNearby";body.append(label,plot,axis,point,note,nearbyRows);root.append(tools,choose,body);
 const scope=e=>[e.tags?.service||e.service,e.tags?.env,e.tags?.region||e.region,e.tags?.account||e.account];
 function collect(source){
  const groups=new Map();
  for(const e of source){
   if(e.kind!=="metric"||!Number.isFinite(e.ms))continue;
   const {metric,value,unit,labels}=e.metadata||{};
   if(!metric||!Number.isFinite(value))continue;
   const tags=Object.keys(labels||{}).sort().map(k=>[k,labels[k]]);
   const key=JSON.stringify([metric,unit,e.format,...scope(e),tags]);
   if(!groups.has(key)){
    const name=[metric,unit,e.format,...scope(e).map(v=>v||"—"),...tags.map(([k,v])=>k+"="+v)].filter(Boolean).join(" · ");
    groups.set(key,{name,points:[]});
   }
   groups.get(key).points.push(e);
  }
  return [...groups.values()];
 }
 function neighbors(source,e){
  const expected=scope(e);
  if(!expected[0])return [];
  const logs=[],spans=[];
  const near=(a,b)=>Math.abs(a.ms-e.ms)-Math.abs(b.ms-e.ms)||a.ms-b.ms;
  for(const x of source){
   if(x.kind==="metric"||!Number.isFinite(x.ms)||Math.abs(x.ms-e.ms)>60000)continue;
   if(!scope(x).every((v,i)=>v===expected[i]))continue;
   const list=x.kind==="span"||x.format==="otlp_span"?spans:logs;
   list.push(x);list.sort(near);if(list.length>6)list.pop();
  }
  return [...logs,...spans].sort((a,b)=>a.ms-b.ms);
 }
 const series=collect(events);
 let options=[],current=null,index=0;
 const drawNumber=v=>Number(v.toPrecision(6)).toString();
 function setup(){
  heading.replaceChildren(icon("trend"),t("時系列指標","Metric series"));
  search.placeholder=t("指標・サービス・ラベルで検索","Search metric, service or labels");
  search.setAttribute("aria-label",search.placeholder);choose.setAttribute("aria-label",heading.textContent);
  const term=search.value.toLowerCase();
  const matches=series.filter(s=>s.name.toLowerCase().includes(term));
  options=matches.slice(0,500);
  choose.replaceChildren(...options.map((s,i)=>new Option(s.name,i)));
  count.textContent=num(options.length)+" / "+num(matches.length);
  if(!options.includes(current)){current=options[0];index=0}
  choose.hidden=body.hidden=!current;
  if(!current){count.textContent=t("時刻・数値のある該当系列なし","No matching timed samples");return}
  choose.value=String(options.indexOf(current));render();
 }
 function paint(){
  if(root.hidden||!current)return;
  const rows=current.points,w=plot.clientWidth,h=plot.clientHeight;
  const ratio=window.devicePixelRatio||1;
  plot.width=w*ratio;plot.height=h*ratio;
  const ctx=plot.getContext("2d"),css=getComputedStyle(root),color=k=>css.getPropertyValue("--"+k);
  ctx.scale(ratio,ratio);
  const a=rows[0].ms,b=rows.at(-1).ms;
  let lo=Infinity,hi=-Infinity;
  for(const e of rows){lo=Math.min(lo,e.metadata.value);hi=Math.max(hi,e.metadata.value)}
  const left=86,right=Math.max(left+1,w-12);
  const x=e=>a===b?(left+right)/2:left+(e.ms-a)/(b-a)*(right-left);
  const scale=Math.max(Math.abs(lo),Math.abs(hi))||1;
  const y=e=>hi===lo?h/2:12+(hi/scale-e.metadata.value/scale)/(hi/scale-lo/scale)*(h-24);
  ctx.font="11px monospace";
  for(const f of hi===lo?[.5]:[0,.25,.5,.75,1]){
   const pos=12+f*(h-24);ctx.fillStyle=color("grid");ctx.fillRect(left,pos,right-left,1);
   ctx.fillStyle=color("dim");ctx.fillText(drawNumber(hi*(1-f)+lo*f),0,pos+4,left-6);
  }
  ctx.fillStyle=color("accent");
  for(const e of rows)ctx.fillRect(x(e)-2,y(e)-2,4,4);
  const selected=rows[index];ctx.fillStyle=color("note");ctx.fillRect(x(selected),0,1,h);
  ctx.strokeStyle=color("note");ctx.lineWidth=2;ctx.beginPath();ctx.arc(x(selected),y(selected),6,0,Math.PI*2);ctx.stroke();
  plot.onclick=event=>{
   const distance=e=>Math.hypot(x(e)-event.offsetX,y(e)-event.offsetY);
   let best=0;
   for(let i=1;i<rows.length;i++)if(distance(rows[i])<distance(rows[best]))best=i;
   index=best;render();
  };
 }
 function render(){
  const rows=current.points,e=rows[index];
  label.textContent=current.name;
  axis.textContent=date(rows[0].ms)+" – "+date(rows.at(-1).ms)+" · "+tz;
  const prev=el("button","",t("前の値","Previous")),next=el("button","",t("次の値","Next"));
  prev.disabled=index===0;next.disabled=index===rows.length-1;
  prev.onclick=()=>{index--;render()};next.onclick=()=>{index++;render()};
  const open=el("button","",t("全サービスの前後 1 分","All services ±1 min"));open.id="metricWindow";
  open.onclick=()=>{
   resetControls();document.querySelector('[data-tab="overview"]').click();filter();
   range(Math.max(min,e.ms-60000),Math.min(max,e.ms+60000));
  };
  const value=e.metadata.value+" "+(e.metadata.unit||"");
  point.replaceChildren(prev,el("span","mono",num(index+1)+" / "+num(rows.length)),next,
   el("strong","green",value),el("span","mono",exact(e,true)),ref(e.id),open);
  note.textContent=t("点を選ぶと前後 1 分の同じサービス・環境・リージョン・アカウントのログとスパンを各 6 件まで表示します。時刻の近さだけでは因果関係を示しません。",
   "Select a point for up to six logs and six spans within ±1 min in the same service, environment, region and account. Proximity does not imply causation.");
  nearbyRows.replaceChildren();
  for(const x of neighbors(allTimed,e)){
   const row=el("div","metric-link");
   row.append(ref(x.id),el("span",isError(x)?"red":"",exact(x,true)+" · "+x.kind+" · "+String(x.message||x.endpoint||x.format).slice(0,240)));
   nearbyRows.append(row);
  }
  if(!nearbyRows.children.length)nearbyRows.append(el("p","muted",t("近接する記録なし","No nearby records")));
  paint();
 }
 search.oninput=setup;choose.onchange=()=>{current=options[+choose.value];index=0;render()};
 // Registered before the main tab handler. The section starts hidden.
 nav.addEventListener("click",()=>{root.hidden=false;setup()});
 for(const id of ["language","precision","zone"])$(id).addEventListener("change",()=>{if(!root.hidden)setup()});
 $("theme").addEventListener("click",paint);window.addEventListener("resize",paint);
 return {collect,neighbors};
})();
