// Independent, portable dashboard layouts. Only the layout is serialized.
const boards=(()=>{
 const nav=el("button"),title=el("span"),root=el("section"),style=el("style");
 nav.dataset.tab=root.id="boards";root.hidden=true;title.dataset.t="ダッシュボード|Dashboards";
 nav.append(icon("trend"),title);document.querySelector('[data-tab="analysis"]').before(nav);
 $("analysis").before(root);
 style.textContent=`
 #boards .panel{margin-bottom:14px}
 #boards .flex>*{min-width:0}
 #boards .flex{margin-bottom:10px}
 #boards .flex:last-child{margin-bottom:0}
 #boards .board-error{margin:6px 0 14px}
 #boards .board-cards{display:grid;grid-template-columns:minmax(0,1fr);gap:18px}
 #boards .board-cards.pair{grid-template-columns:repeat(2,minmax(0,1fr))}
 #boards .board-cards.pair>div+div{border-left:1px solid var(--stroke);padding-left:18px}
 #boards .board-value{font-size:22px}
 #boards .board-summary{display:flex;align-items:baseline;justify-content:space-between;gap:8px;flex-wrap:wrap}
 #boards .board-canvas{width:100%;touch-action:pan-y}
 #boards .board-readout{min-height:24px;color:var(--light)}
 #boards .board-config input{width:100%}
 #boards .board-config select{max-width:100%}
 #boards .board-config label{display:grid;gap:4px}
 #boards .board-edit{display:grid;grid-template-columns:minmax(8em,1fr) minmax(8em,1fr) minmax(10em,2fr) auto;gap:8px;align-items:end;margin-bottom:10px}
 #boards .board-edit>*{min-width:0}
 #boards .board-links{padding:10px 0 0;max-height:220px;overflow:auto}
 #boards .board-links button{white-space:normal;text-align:left;justify-content:start}
 #boards .board-links:empty{display:none}
 #boards button{white-space:normal}
 @media(max-width:850px){
  #boards .board-cards.pair{grid-template-columns:minmax(0,1fr)}
  #boards .board-cards.pair>div+div{border-left:none;border-top:1px solid var(--stroke);padding:10px 0 0}
  #boards .board-edit{grid-template-columns:minmax(0,1fr) minmax(0,1fr)}
 }
 @media(max-width:500px){#boards .board-edit{grid-template-columns:minmax(0,1fr)}}
 `;
 document.head.append(style);
 const types=new Map([
  ["heat","応答時間の分布|Latency heatmap"],["requests","HTTP リクエスト|HTTP requests"],
  ["rate","HTTP エラー率|HTTP error rate"],["failed","HTTP 4xx・5xx|HTTP 4xx and 5xx"],
  ["p95","応答時間 P95|P95 latency"],["mean","平均応答時間|Mean latency"],
  ["errors","エラーイベント|Error events"],["changes","変更イベント|Change events"],
  ["events","全イベント|All events"]
 ]);
 const schema="incidentrail.boards.v1",limits=[10,50,100,250,500,1000,Infinity];
 const captions=["<10","10–50","50–100","100–250","250–500","500–1k","≥1k"];
 const widget=type=>({type,title:"",query:""});
 function preset(pair){
  if(!pair)return {pair,at:first,base:first,length:last-first+1};
  const onset=Date.parse(stats.start),end=Date.parse(stats.end);
  const at=Number.isFinite(onset)?onset:first+Math.floor((last-first+1)/2);
  const length=Math.max(1,end>=at?end-at:Math.min(last-at+1,(stats.window_seconds||300)*1000));
  return {pair,at,base:at-length,length};
 }
 const initial=()=>({schema,title:"",widgets:["heat","requests","rate"].map(widget),period:preset(false)});
 let config=initial(),low=0,high=config.period.length,editing=false;
 const tools=el("div","panel pad"),builder=el("div","panel pad board-config"),plots=el("div"),notice=el("div","yellow board-error");
 notice.id="boardNotice";notice.role="status";root.append(tools,notice,builder,plots);
 const button=(id,caption,act,symbol)=>{
  const node=el("button");if(id)node.id=id;
  if(symbol)node.append(icon(symbol));node.append(caption);node.onclick=act;
  return node;
 };
 function field(parent,caption,id,kind,val,size){
  const label=el("label","muted"),node=el("input");
  node.id=id;node.type=kind;if(size)node.maxLength=size;node.value=val;
  label.append(caption,node);parent.append(label);return node;
 }
 function verify(test){if(!test)throw Error("Invalid layout")}
 function exactKeys(obj,keys){
  verify(obj&&typeof obj==="object"&&!Array.isArray(obj)&&Object.keys(obj).length===keys.length&&keys.every(k=>Object.hasOwn(obj,k)));
 }
 function textWithin(s,n){return typeof s==="string"&&s.length<=n&&!/[\r\n]/.test(s)}
 function validate(data){
  exactKeys(data,["schema","title","widgets","period"]);
  verify(data.schema===schema&&textWithin(data.title,80)&&Array.isArray(data.widgets)&&data.widgets.length>=1&&data.widgets.length<=8);
  for(const cell of data.widgets){
   exactKeys(cell,["type","title","query"]);
   verify(types.has(cell.type)&&textWithin(cell.title,80)&&textWithin(cell.query,2048));
   compileSearch(cell.query.trim());
  }
  const p=data.period;
  exactKeys(p,["pair","at","base","length"]);
  verify(typeof p.pair==="boolean"&&Number.isSafeInteger(p.length)&&p.length>0);
  for(const start of [p.at,p.base]){
   verify(Number.isSafeInteger(start)&&Number.isSafeInteger(start+p.length));
   verify(start>=-62135596800000&&start+p.length<=253402300799999);
  }
 }
 function decode(data){
  const {viewport,...layout}=data;
  validate(layout);
  const window=viewport===undefined?[0,layout.period.length]:viewport;
  verify(Array.isArray(window)&&window.length===2&&window.every(Number.isSafeInteger)&&
    window[0]>=0&&window[1]<=layout.period.length&&window[0]<window[1]);
  return {layout,window};
 }
 function snapshot(){return structuredClone({...config,viewport:[low,high]})}
 function restore(data){
  const decoded=decode(data);
  config=decoded.layout;[low,high]=decoded.window;
  editing=false;notice.textContent="";display();
 }
 function save(){
  const file=new Blob([JSON.stringify(snapshot(),null,2)],{type:"application/json"});
  const link=el("a");link.download="incidentrail-dashboard.json";link.href=URL.createObjectURL(file);
  link.click();setTimeout(()=>URL.revokeObjectURL(link.href),5000);
 }
 const upload=el("input");upload.type="file";upload.accept=".json";upload.id="boardFile";upload.hidden=true;
 upload.onchange=async()=>{
  const file=upload.files[0];if(!file)return;
  upload.value="";
  try{
   verify(file.size<=256*1024);const data=JSON.parse(await file.text());decode(data);
   if(confirm(t("現在の構成を置き換えますか？","Replace the current layout?")))restore(data);
  }catch{notice.textContent=t("構成ファイルの形式、検索条件、サイズ（256 KiB まで）を確認してください。","Check layout format, filters and size (up to 256 KiB).")}
 };
 function edit(){
  const draft=structuredClone(config);
  function redrawEditor(){
   builder.replaceChildren();builder.hidden=false;
   const top=el("div","flex");builder.append(top);
   const title=field(top,t("ダッシュボード名","Dashboard name"),"boardTitle","text",draft.title,80);
   title.oninput=()=>draft.title=title.value;
   top.append(el("span","muted",t("検索例　service:checkout env:prod　　設定ファイルの入力内容は匿名化されません。","Example query  service:checkout env:prod · Entered text is unmasked in saved layouts.")));
   for(const [i,w] of draft.widgets.entries()){
    const row=el("div","board-edit"),label=el("label","muted"),select=el("select");
    for(const [key,name] of types)select.add(new Option(tr(name),key));
    select.value=w.type;select.onchange=()=>w.type=select.value;
    label.append(t("指標 ","Metric ")+(i+1),select);row.append(label);
    const caption=field(row,t("表示名","Title"),"boardName"+i,"text",w.title,80);
    caption.oninput=()=>w.title=caption.value;
    const query=field(row,t("検索条件","Query"),"boardQuery"+i,"text",w.query,2048);
    query.oninput=()=>w.query=query.value;
    const actions=el("div","group");
    function swap(j){[draft.widgets[i],draft.widgets[j]]=[draft.widgets[j],w];redrawEditor()}
    const up=button("","↑",()=>swap(i-1)),down=button("","↓",()=>swap(i+1));
    up.title=t("上へ","Move up");down.title=t("下へ","Move down");
    const del=button("",t("削除","Delete"),()=>{draft.widgets.splice(i,1);redrawEditor()});
    up.disabled=i===0;down.disabled=i===draft.widgets.length-1;del.disabled=draft.widgets.length===1;
    actions.append(up,down,del);row.append(actions);builder.append(row);
   }
   const bar=el("div","flex"),add=button("boardAdd",t("ウィジェット追加","Add widget"),()=>{draft.widgets.push(widget("events"));redrawEditor()},"plus");
   add.disabled=draft.widgets.length===8;
   bar.append(add,el("span","grow"),button("boardCancel",t("キャンセル","Cancel"),()=>{editing=false;notice.textContent="";display()}),
    button("boardApply",t("適用","Apply"),()=>{
     try{validate(draft);config=draft;editing=false;notice.textContent="";display()}
     catch(err){notice.textContent=t("検索条件を確認してください。","Check query syntax. ")+err.message}
    }));
   builder.append(bar);
  }
  redrawEditor();
 }
 const utcInput=ms=>new Date(ms).toISOString().slice(0,23);
 function display(){
  tools.replaceChildren();builder.hidden=!editing;
  const firstBar=el("div","flex"),heading=el("h2","grow");
  heading.append(icon("trend"),config.title||t("ダッシュボード","Dashboard"));
  firstBar.append(heading);tools.append(firstBar);
  if(!editing)firstBar.append(
   button("boardEdit",t("構成を編集","Customize"),()=>{editing=true;display();edit()},"lanes"),
   button("boardSave",t("構成を保存","Save layout"),save,"download"),
   button("boardLoad",t("構成を読込","Load layout"),()=>upload.click(),"upload"),upload);
  const p=config.period;
  if(!editing){
   const toolbar=el("div","flex");
   const single=button("boardFull",t("全期間","Full report"),()=>restore({...config,period:preset(false)}));
   const pair=button("boardPair",t("平常時と比較","Compare baseline"),()=>restore({...config,period:preset(true)}));
   pair.setAttribute("aria-pressed",String(p.pair));
   toolbar.append(single,pair,el("span","grow"),button("boardOut",t("縮小","Out"),()=>zoom(2,.5),"minus"),
    button("boardFit",t("元の範囲","Fit"),()=>setRange(0,p.length)),button("boardIn",t("拡大","In"),()=>zoom(.5,.5),"plus"));
   tools.append(toolbar);
   if(p.pair){
    const dates=el("div","flex");
    const a=field(dates,t("基準開始 UTC ","Baseline UTC "),"boardBase","datetime-local",utcInput(p.base));
    const b=field(dates,t("対象開始 UTC ","Incident UTC "),"boardAt","datetime-local",utcInput(p.at));
    a.step=b.step=".001";
    const len=field(dates,t("各期間の秒数 ","Seconds per window "),"boardSeconds","number",p.length/1000);
    len.min=len.step=".001";len.style.width="8em";
    dates.append(button("boardDates",t("期間を適用","Set periods"),()=>{
     try{
      verify(a.value&&b.value&&len.value&&len.checkValidity());
      restore({...config,period:{pair:true,base:Date.parse(a.value+"Z"),at:Date.parse(b.value+"Z"),length:Math.round(Number(len.value)*1000)}});
     }catch{notice.textContent=t("開始日時と期間を確認してください。","Check start times and lengths.")}
    }));
    tools.append(dates,el("p","yellow",t("基準の初期値は直前の同じ長さの期間です。正常性は未確認です。対象の初期値は推定発生時刻、未確定なら全期間の中間です。","The initial baseline is the preceding equal interval. It may contain errors. The incident starts at estimated onset or the report midpoint if unknown.")));
   }
  }
  tools.append(el("p","muted",t("ホイール・ドラッグで全グラフを同期拡大。クリックで根拠を表示。時刻不明は除外します。保存する構成名や検索語は匿名化されません。","Wheel or drag to zoom all plots. Click for evidence. Untimed events are excluded. Saved titles and queries are unmasked.")));
  render();
 }
 function zoom(scale,ratio){
  const size=clamp(Math.round((high-low)*scale),1,config.period.length);
  const at=clamp(Math.round(low+ratio*(high-low-size)),0,config.period.length-size);
  setRange(at,at+size);
 }
 function setRange(a,b){low=a;high=b;render()}
 function matches(type,e){
  if(["rate","requests","failed"].includes(type))return e.status>=100&&e.status<=599;
  if(["heat","mean","p95"].includes(type))return Number.isFinite(e.latency_ms)&&e.latency_ms>=0;
  return true;
 }
 function signal(type,e){
  if(type==="rate"||type==="failed")return e.status>=400;
  if(type==="errors")return isError(e);
  if(type==="changes")return isChange(e);
  return true;
 }
 function measure(type,rows){
  if(!rows.length)return null;
  if(type==="mean")return rows.reduce((sum,e)=>sum+e.latency_ms/rows.length,0);
  if(type==="p95")return rows.map(e=>e.latency_ms).sort((a,b)=>a-b)[Math.ceil(rows.length*.95)-1];
  const count=rows.reduce((sum,e)=>sum+Number(signal(type,e)),0);
  return type==="rate"?100*count/rows.length:count;
 }
 function collect(type,rows,from,to,n){
  const bins=Array.from({length:n},()=>({rows:[],heat:new Uint32Array(limits.length)})),all=[];
  for(const e of rows){
   if(!Number.isFinite(e.ms)||e.ms<from||e.ms>=to||!matches(type,e))continue;
   const bin=bins[Math.min(n-1,Math.floor((e.ms-from)*n/(to-from)))];
   bin.rows.push(e);all.push(e);
   if(type==="heat")bin.heat[limits.findIndex(end=>e.latency_ms<end)]++;
  }
  let max=0;
  for(const b of bins){
   b.value=measure(type,b.rows);
   max=type==="heat"?Math.max(max,...b.heat):Math.max(max,b.value??0);
  }
  return {from,to,bins,max,total:measure(type,all),count:all.length};
 }

 const valueOf=(type,n)=>n==null?"—":type==="rate"?pct(n):num(n,3)+(["mean","p95"].includes(type)?" ms":"");
 const stamp=ms=>date(ms)+"."+new Date(ms).toISOString().slice(20,23);
 let redraw=[],cursor=null;
 function sync(x){
  cursor=x;
  for(const paint of redraw)paint();
 }
 function makeGraph(holder,type,model,peak,caption,compare){
  const card=el("div"),head=el("div","board-summary"),unit=type==="heat"?t(" 件"," samples"):"";
  const label=el("strong","board-value "+(compare?"blue":"green"),valueOf(type,model.total)+(model.total==null?"":unit));
  head.append(el("strong","",caption),label);
  const plot=el("canvas","board-canvas"),current=el("div","board-readout mono"),links=el("div","flex board-links");
  const heat=type==="heat",height=heat?184:132,count=model.bins.length,left=heat?60:54,bottom=height-25;
  plot.style.height=height+"px";plot.tabIndex=0;
  plot.setAttribute("aria-label",caption+" · "+tr(types.get(type))+" · "+label.textContent);
  card.append(head,el("div","mono muted",stamp(model.from)+" – "+stamp(model.to)+" "+tz),plot,current,links);holder.append(card);
  let drag=null,point=null,row=0;
  function scale(){return Math.max(1,plot.clientWidth-left-8)}
  function paint(){
   if(!plot.clientWidth)return;
   const ratio=window.devicePixelRatio||1,w=plot.clientWidth,step=scale()/count;
   if(plot.width!==Math.round(w*ratio)||plot.height!==Math.round(height*ratio)){
    plot.width=Math.round(w*ratio);plot.height=Math.round(height*ratio);
   }
   const ctx=plot.getContext("2d"),css=getComputedStyle(root),color=k=>css.getPropertyValue("--"+k);
   ctx.setTransform(ratio,0,0,ratio,0,0);ctx.clearRect(0,0,w,height);
   ctx.font="11px monospace";ctx.fillStyle=color("dim");
   const gap=heat?bottom/limits.length:bottom/4;
   if(heat){
    for(let i=0;i<limits.length;i++)ctx.fillText(captions[i],0,bottom-gap*(i+.5)+4,left-3);
   }else{
    for(let i=0;i<=4;i++){
     const y=bottom-i*(bottom-12)/4;
     ctx.fillStyle=color("grid");ctx.fillRect(left,y,scale(),1);ctx.fillStyle=color("dim");
     ctx.fillText(num(peak*i/4,2),0,y+3,left-3);
    }
   }
   const hue=heat?"accent":["failed","rate","errors"].includes(type)?"error":type==="changes"?"change":compare?"note":"accent";
   const width=Math.max(1,step-Math.min(2,step/5));
   for(const [i,b] of model.bins.entries()){
    const px=left+step*i;
    if(heat){
     for(let j=0;j<limits.length;j++){
      const freq=b.heat[j];
      ctx.fillStyle=color(freq?hue:"grid");ctx.globalAlpha=freq ? .25+.75*Math.sqrt(freq/peak) : .58;
      ctx.fillRect(px,bottom-(j+1)*gap,width,gap-2);
     }
     ctx.globalAlpha=1;
    }else if(b.value!==null){
     ctx.fillStyle=color(hue);
     const h=Math.max(2,(b.value/peak)*(bottom-12));ctx.fillRect(px,bottom-h,width,h);
    }
   }
   ctx.fillStyle=color("dim");
   for(const ratio of w<380?[0,1]:[0,.5,1]){
    const at=Math.floor(model.from+ratio*(model.to-model.from));
    const label=stamp(at).slice(model.to-model.from>=86400000?5:11,model.to-model.from<10000?23:19);
    ctx.textAlign=ratio===0?"left":ratio===1?"right":"center";
    ctx.fillText(label,left+ratio*scale(),height-7,(scale()-3)/(w<380?2:3));
   }
   ctx.textAlign="left";
   if(cursor!=null){
    ctx.fillStyle=color("fg");ctx.globalAlpha=.13;
    ctx.fillRect(left+step*cursor,0,step,bottom);ctx.globalAlpha=1;
    if(heat&&point===cursor){
     ctx.strokeStyle=color("fg");ctx.strokeRect(left+step*cursor,bottom-(row+1)*gap,width,gap-2);
    }
   }
   if(drag!=null&&point!=null){
    ctx.fillStyle=color("note");ctx.globalAlpha=.25;ctx.fillRect(left+step*Math.min(drag,point),0,step*(Math.abs(drag-point)+1),bottom);ctx.globalAlpha=1;
   }
   if(cursor==null){
    current.textContent=model.count===0?t("この期間の該当データなし","No matching samples in this period"):
     heat?t("単位 ms · 濃さは件数、最大 ","ms · Cell intensity by count, max ")+num(peak):
     t("対象 ","Sample size ")+num(model.count);
   }else{
    const b=model.bins[cursor],range=stamp(boundary(cursor)).slice(11)+" – "+stamp(boundary(cursor+1)).slice(11);
    const detail=heat&&point===cursor?captions[row]+" ms · "+num(b.heat[row]):valueOf(type,b.value);
    current.textContent=range+" · "+detail+" / n="+num(b.rows.length);
   }
  }
  function boundary(i){return model.from+Math.ceil(i*(model.to-model.from)/count)}
  function inspect(i){
   const b=model.bins[i],found=heat?b.rows.filter(e=>limits.findIndex(a=>e.latency_ms<a)===row):b.rows.filter(e=>signal(type,e));
   links.replaceChildren();
   const caption=stamp(boundary(i))+" – "+stamp(boundary(i+1))+(heat?" · "+captions[row]+" ms":"")+" · "+num(found.length)+t(" 件"," events");
   const close=button("",t("閉じる","Close"),()=>links.replaceChildren(),"x");
   links.append(el("small","mono muted",caption),close);
   moreRows(links,found,e=>{
    const b=ref(e.id);
    b.append(" · "+(e.tags?.service||e.service||e.format)+(isError(e)?" · "+(e.status||e.kind):"")+(Number.isFinite(e.latency_ms)?" · "+num(e.latency_ms,3)+" ms":""));
    links.append(b);
   },12);
  }
  function column(e){return clamp(Math.floor((e.offsetX-left)*count/scale()),0,count-1)}
  function pointAt(e){
   point=column(e);row=clamp(Math.floor((bottom-e.offsetY)*limits.length/bottom),0,limits.length-1);sync(point);
  }
  plot.onpointermove=pointAt;
  plot.onpointerleave=()=>{if(drag==null){point=null;sync(null)}};
  plot.onpointerdown=e=>{
   if(e.button!==0||!e.isPrimary)return;
   plot.setPointerCapture(e.pointerId);drag=column(e);pointAt(e);
  };
  plot.onpointercancel=()=>{drag=point=null;sync(null)};
  plot.onpointerup=e=>{
   if(drag==null||!e.isPrimary)return;
   const start=drag;drag=null;pointAt(e);
   if(start===point){inspect(point);return}
   setRange(low+boundary(Math.min(start,point))-model.from,low+boundary(Math.max(start,point)+1)-model.from);
  };
  plot.onwheel=e=>{
   if(e.ctrlKey||!e.deltaY)return;
   e.preventDefault();zoom(e.deltaY>0?2:.5,clamp((e.offsetX-left)/scale(),0,1));
  };
  plot.onkeydown=e=>{
   if(!["ArrowLeft","ArrowRight","ArrowUp","ArrowDown","Enter","Escape"].includes(e.key))return;
   e.preventDefault();
   if(e.key==="Escape"){links.replaceChildren();point=null;sync(null);return}
   point=clamp((point??0)+Number(e.key==="ArrowRight")-Number(e.key==="ArrowLeft"),0,count-1);
   row=clamp(row+Number(e.key==="ArrowUp")-Number(e.key==="ArrowDown"),0,limits.length-1);
   sync(point);if(e.key==="Enter")inspect(point);
  };
  plot.onblur=()=>{point=null;sync(null)};
  redraw.push(paint);paint();
 }
 function render(){
  plots.replaceChildren();redraw=[];cursor=null;
  const p=config.period,n=Math.min(42,high-low),windows=p.pair?[p.base,p.at]:[p.at];
  if(allTimed.length&&windows.some(ms=>ms+low<first||ms+high>last+1)){
   plots.append(el("div","alert",t("観測範囲外の時間を含みます。記録がない区間は正常と判断できません。","The selection extends beyond observed timestamps. Missing observations do not imply normal operation.")));
  }
  for(const w of config.widgets){
   const box=panel(plots,w.title||tr(types.get(w.type)),"trend");
   if(w.title||w.query)box.append(el("p","mono muted",[w.title?tr(types.get(w.type)):"",w.query].filter(Boolean).join(" · ")));
   const matching=w.query?allTimed.filter(compileSearch(w.query.trim())):allTimed;
   const models=windows.map(ms=>collect(w.type,matching,ms+low,ms+high,n));
   const peak=w.type==="rate"?100:Math.max(...models.map(m=>m.max))||1;
   const grid=el("div","board-cards"+(p.pair?" pair":""));
   for(const [i,m] of models.entries())makeGraph(grid,w.type,m,peak,
    !p.pair?t("対象期間","Selected range"):i===0?t("基準期間","Baseline"):t("対象期間","Incident"),p.pair&&i===0);
   box.append(grid);
   if(p.pair&&models.every(m=>m.total!=null)){
    const delta=models[1].total-models[0].total;
    box.firstChild.append(el("span","chip","Δ "+(delta>0?"+":"")+(w.type==="rate"?num(delta,3)+" pp":valueOf(w.type,delta))));
   }
  }
  sync(null);
 }
 nav.addEventListener("click",()=>{root.hidden=false;display()});
 window.addEventListener("resize",()=>{if(!root.hidden)sync(null)});
 $("theme").addEventListener("click",()=>{if(!root.hidden)sync(null)});
 for(const id of ["zone","language"])$(id).addEventListener("change",()=>{if(!root.hidden)display()});
 return {collect,restore,snapshot,window:()=>[low,high]};
})();
