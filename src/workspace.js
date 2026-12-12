// Local investigation state. A session is written only on explicit download.
const workspace=(()=>{
 const tab=id=>document.querySelector('[data-tab="'+id+'"]');
 const root=el("section"),nav=el("button");
 root.hidden=true;nav.dataset.tab=root.id="workspace";
 const style=el("style");
 style.textContent=`
 #workspace .ws-columns{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:14px}
 #workspace .panel{margin:0 0 14px}
 #workspace .ws-columns .panel{margin:0}
 #workspace h2,#workspace p,#workspace .flex,#contextLogs summary{margin-bottom:10px}
 #workspace .flex>*{min-width:0}
 #workspace .ws-item{padding:10px 0;border-top:1px solid var(--stroke)}
 #workspace .ws-item p{margin:2px 0 0;white-space:pre-wrap}
 #workspace label,#workspace textarea{display:block;width:100%}
 #workspace textarea,#workspace input[type=file]{margin-top:6px}
 #workspace button,#contextLogs button{white-space:normal}
 #workspace .ws-config{margin-top:14px}
 #workspace .ws-delta{display:grid;grid-template-columns:minmax(0,2fr) repeat(2,minmax(0,1fr));gap:12px}
 #workspace .ws-delta span{white-space:pre-wrap}
 #workspace .ws-delta strong{display:block}
 #contextLogs{margin-top:14px}
 #contextLogs summary{cursor:pointer;color:var(--accent)}
 #contextLogs select{max-width:100%}
 #contextResults{max-height:320px;overflow:auto;margin-top:10px}
 #contextResults button{display:block;width:100%;text-align:left;margin-bottom:4px}
 #contextResults span{display:block}
 @media(max-width:760px){#workspace .ws-columns,#workspace .ws-delta{grid-template-columns:1fr}}
 `;
 document.head.append(style);
 function label(tag,words,cls=""){
  const node=el(tag,cls,tr(words));node.dataset.t=words;return node;
 }
 function action(id,words,handler,symbol){
  const b=el("button");if(id)b.id=id;
  if(symbol)b.append(icon(symbol));b.append(label("span",words));b.onclick=handler;return b;
 }
 function box(words,symbol,parent=root){
  const section=panel(parent,"",symbol);section.firstChild.append(label("span",words));return section;
 }
 function field(parent,id,words,type,limit){
  const wrap=el("label"),node=el(type==="textarea"?"textarea":"input");
  if(type!=="textarea")node.type=type;
  if(limit)node.maxLength=limit;
  node.id=id;wrap.append(label("span",words),node);parent.append(wrap);
  return node;
 }
 nav.append(icon("list"),label("span","調査ノート|Workspace"));
 tab("overview").after(nav);$("diagnostics").before(root);
 // Also support being injected after the report's tab handlers were registered.
 nav.onclick=()=>{
  document.querySelectorAll("[data-tab]").forEach(b=>{
   b.classList.toggle("on",b===nav);$(b.dataset.tab).hidden=b!==nav;
  });
 };
 const session=box("調査セッション|Investigation session","file"),commands=el("div","flex");
 const notice=el("p","yellow");notice.role="status";notice.id="sessionStatus";
 const upload=el("input");upload.id="sessionFile";upload.type="file";upload.accept=".json";upload.hidden=true;
 commands.append(action("saveSession","JSON を保存|Save JSON",download,"download"),
  action("loadSession","JSON から再開|Resume from JSON",()=>upload.click(),"upload"),upload,
  action("backToLogs","タイムラインへ|Timeline",()=>tab("overview").click(),"trail"));
 session.append(commands,label("p","このタブ内だけに保持します。再開には JSON を保存してください。検索語・入力したメモは匿名化されません。共有前に内容を確認してください。|Save JSON before closing this tab. Your queries and notes are unmasked. Review the file before sharing.","muted"),notice);
 const columns=el("div","ws-columns");root.append(columns);
 const searches=box("保存した検索|Saved searches","search",columns);
 const form=el("form","flex"),name=el("input","grow"),savedList=el("div"),preview=el("p","muted");
 name.id="searchName";name.maxLength=80;name.required=true;
 const add=action("saveSearch","現在の条件を保存|Save current filters",null,"plus");
 form.append(name,add);searches.append(preview,form,savedList);
 const journal=box("調査記録|Investigation notes","list",columns);
 const findings=field(journal,"findings","確認した事実・調査結果|Findings","textarea",16000);
 const hypotheses=field(journal,"hypotheses","仮説・次に確認すること|Hypotheses and next steps","textarea",16000);
 findings.rows=hypotheses.rows=4;
 const pinnedList=el("div");
 journal.append(label("h3","ピン留めした根拠|Pinned evidence"),pinnedList);
 const saved=new Map(),pins=new Set();
 const fields=["service","resource","kind","severity","metricType","laneMode","zone","precision"];
 function capture(){
  return {query:$("search").value,filters:Object.fromEntries(fields.map(k=>[k,$(k).value])),
   errors:on("errors"),group:on("group"),focusKey,start,end,
   facets:Array.from(facetFilters,([k,vs])=>[k,[...vs]])};
 }
 function summary(s){
  const parts=[s.query,...["service","kind","severity","resource"].map(k=>s.filters[k]),
   s.errors?t("エラーのみ","Errors"):"",s.focusKey&&resourceLabel(s.focusKey),
   ...s.facets.map(([k,vs])=>k+"="+vs.join(", "))].filter(Boolean);
  parts.push(s.start===min&&s.end===max?t("全期間","Full range"):
   new Date(s.start).toISOString()+" – "+new Date(s.end).toISOString());
  return parts.join(" · ");
 }
 function apply(s){
  resetControls();
  for(const k of fields)$(k).value=s.filters[k];
  $("search").value=s.query;
  for(const k of ["errors","group"])$(k).setAttribute("aria-pressed",String(s[k]));
  for(const [k,values] of s.facets)facetFilters.set(k,new Set(values));
  focusKey=s.focusKey;start=s.start;end=s.end;
  refreshClock();renderAnalysis();tab("overview").click();filter();
 }
 function render(){
  name.placeholder=t("検索名","Search name");name.setAttribute("aria-label",name.placeholder);
  preview.textContent=t("現在の条件　","Current filters · ")+summary(capture());
  savedList.replaceChildren();
  for(const [key,s] of saved){
   const row=el("div","flex ws-item"),caption=el("div","grow");
   caption.append(el("strong","",key),el("p","mono muted",summary(s)));
   row.append(caption,action("","適用|Apply",()=>apply(s)),
    action("","削除|Delete",()=>{saved.delete(key);render()}));savedList.append(row);
  }
  pinnedList.replaceChildren();
  if(!pins.size)pinnedList.append(label("p","イベント詳細から根拠をピン留めできます。|Pin evidence from event details.","muted"));
  for(const id of pins){
   const row=el("div","flex ws-item"),e=byId.get(id),caption=el("div","grow",brief(e));
   if(notes.has(id))caption.append(el("p","muted",notes.get(id)));
   row.append(ref(id),caption,action("","解除|Unpin",()=>{pins.delete(id);render()}));pinnedList.append(row);
  }
 }
 nav.addEventListener("click",render);
 $("language").addEventListener("change",()=>{if(!root.hidden){render();drawDiff()}});
 $("detail").addEventListener("close",()=>{if(!root.hidden)render()});
 form.onsubmit=ev=>{
  ev.preventDefault();const key=name.value.trim();
  if(!key||saved.has(key)||saved.size>=50){
   notice.textContent=t("重複しない検索名を指定してください（最大 50 件）。","Use a unique name for up to 50 searches.");return;
  }
  try{
   const current=capture();validateView(current);saved.set(key,current);
   name.value="";notice.textContent="";render();
  }catch{notice.textContent=t("検索式と条件数を確認してください。","Check the query and number of filters.")}
 };

 // Context always uses retained evidence, even when the current query hides it.
 const context=el("details"),scope=el("select"),radius=el("select"),results=el("div");
 context.id="contextLogs";scope.id="contextScope";radius.id="contextSize";results.id="contextResults";
 for(const n of [3,10,25])radius.add(new Option("± "+n,n));
 scope.onchange=radius.onchange=drawContext;
 const choices=el("div","flex");choices.append(scope,radius);
 context.append(label("summary","前後のログ|Surrounding logs"),choices,
  label("p","画面の絞り込みを解除して参照します。時刻不明はファイル順のみ。近接だけでは因果関係を示しません。|Ignores timeline filters. Untimed events appear only in file order. Proximity alone does not imply causation.","muted"),results);
 context.ontoggle=()=>{if(context.open)drawContext()};
 $("eventMessage").after(context);
 const pin=action("pinEvent","ピン留め|Pin evidence",()=>{
  if(!active)return;
  if(!pins.delete(active.id))pins.add(active.id);
  updatePin();
 });
 $("eventTags").after(pin);
 function updatePin(){
  const selected=pins.has(active.id);
  pin.setAttribute("aria-pressed",String(selected));pin.disabled=!selected&&pins.size>=200;
  pin.textContent=selected?t("ピン留め解除","Unpin"):t("ピン留め","Pin evidence");
 }
 function brief(e){return (e.service||e.format)+" · "+String(e.message||e.endpoint||e.kind).slice(0,240)}
 function setContext(){
  if(!active)return;
  updatePin();
  const previous=scope.value;
  scope.setAttribute("aria-label",t("ログの範囲","Context scope"));
  radius.setAttribute("aria-label",t("前後の件数","Rows per side"));
  scope.replaceChildren(new Option(t("同じファイル・記録順","Same file · record order"),"file"));
  if(Number.isFinite(active.ms)){
   scope.add(new Option(t("すべて・時刻順","All · chronological"),"time"));
   if(active.service)scope.add(new Option(t("同じサービス","Same service"),"service"));
   for(const key of eventResources.get(active.id))scope.add(new Option(resourceLabel(key),"resource:"+key));
   if(active.trace_id)scope.add(new Option("Trace ID","trace"));
   if(active.request_id)scope.add(new Option("Request ID","request"));
  }
  if([...scope.options].some(o=>o.value===previous))scope.value=previous;
  if(context.open)drawContext();
 }
 new MutationObserver(setContext).observe($("eventId"),{childList:true});
 function drawContext(){
  if(!active)return;
  const e=active,k=scope.value,n=Number(radius.value);
  let pool;
  switch(k){
   case "file":pool=events.filter(x=>x.source===e.source).sort((a,b)=>a.line-b.line||a.id-b.id);break;
   case "time":pool=allTimed;break;
   case "service":pool=allTimed.filter(x=>x.service===e.service);break;
   case "trace":pool=allTimed.filter(x=>x.trace_id===e.trace_id);break;
   case "request":pool=allTimed.filter(x=>x.request_id===e.request_id);break;
   default:pool=allTimed.filter(x=>eventResources.get(x.id).includes(k.slice(9)));
  }
  const index=pool.indexOf(e);results.replaceChildren();if(index<0)return;
  for(const x of pool.slice(Math.max(0,index-n),index+n+1)){
   const row=ref(x.id);
   row.append(" · "+exact(x,true)+" · "+x.source+":"+x.line,el("span",isError(x)?"red":"",brief(x)));
   if(x===e){row.classList.add("on");row.setAttribute("aria-current","true")}
   results.append(row);
  }
  const current=results.querySelector(".on");
  results.scrollTop=current.offsetTop-results.firstChild.offsetTop-results.clientHeight/2+current.offsetHeight/2;
 }

 // Validate completely before changing any controls or replacing notes.
 const check=condition=>{if(!condition)throw Error("Invalid input")};
 const string=(s,n)=>typeof s==="string"&&s.length<=n;
 const array=(a,n)=>Array.isArray(a)&&a.length<=n;
 const schema="incidentrail.session.v1",limit=8*1024*1024;
 function shape(obj,keys){
  check(obj&&typeof obj==="object"&&!Array.isArray(obj)&&Object.keys(obj).length===keys.length&&keys.every(k=>Object.hasOwn(obj,k)));
 }
 function validateView(v){
  shape(v,["query","filters","errors","group","focusKey","start","end","facets"]);
  check(string(v.query,2048)&&!/[\r\n]/.test(v.query)&&typeof v.errors==="boolean"&&typeof v.group==="boolean");
  compileSearch(v.query.trim());shape(v.filters,fields);
  for(const k of fields)check([...$(k).options].some(o=>o.value===v.filters[k]));
  check(v.focusKey===""||resourceCatalog.has(v.focusKey));
  check(Number.isSafeInteger(v.start)&&Number.isSafeInteger(v.end)&&min<=v.start&&v.start<v.end&&v.end<=max);
  check(array(v.facets,32));
  const seen=new Set();let count=0;
  for(const pair of v.facets){
   check(array(pair,2)&&pair.length===2);
   const [k,values]=pair;
   check(facetLabels.has(k)&&!seen.has(k)&&array(values,256)&&values.length>0);
   seen.add(k);count+=values.length;
   check(count<=256&&new Set(values).size===values.length&&values.every(x=>string(x,4096)));
  }
 }
 function snapshot(hash){
  return {schema,hash,current:capture(),searches:[...saved],pins:[...pins],notes:[...notes],
   findings:findings.value,hypotheses:hypotheses.value};
 }
 function validate(s,hash){
  shape(s,["schema","hash","current","searches","pins","notes","findings","hypotheses"]);
  check(s.schema===schema&&s.hash===hash&&string(s.findings,16000)&&string(s.hypotheses,16000));
  validateView(s.current);
  check(array(s.searches,50)&&array(s.pins,200)&&array(s.notes,events.length));
  check(s.pins.every(id=>byId.has(id))&&new Set(s.pins).size===s.pins.length);
  for(const [key,items] of [["searches",s.searches],["notes",s.notes]]){
   const seen=new Set();
   for(const pair of items){
    check(array(pair,2)&&pair.length===2&&!seen.has(pair[0]));seen.add(pair[0]);
    if(key==="searches"){
     check(string(pair[0],80)&&pair[0].trim());validateView(pair[1]);
    }else check(byId.has(pair[0])&&string(pair[1],4000));
   }
  }
 }
 function restore(s,hash,approve){
  validate(s,hash);if(!approve())return;
  saved.clear();notes.clear();pins.clear();
  for(const [k,v] of s.searches)saved.set(k,v);
  for(const [k,v] of s.notes)notes.set(k,v);
  for(const id of s.pins)pins.add(id);
  findings.value=s.findings;hypotheses.value=s.hypotheses;
  clearDiff();notice.textContent="";render();apply(s.current);
 }
 let fingerprint;
 async function identify(){
  if(!fingerprint){
   const bytes=new TextEncoder().encode($("data").textContent);
   const hash=await crypto.subtle.digest("SHA-256",bytes);
   fingerprint=Array.from(new Uint8Array(hash),n=>n.toString(16).padStart(2,"0")).join("");
  }
  return fingerprint;
 }
 async function download(){
  try{
   const hash=await identify(),data=snapshot(hash);validate(data,hash);
   const blob=new Blob([JSON.stringify(data)],{type:"application/json"});check(blob.size<=limit);
   const a=el("a");a.href=URL.createObjectURL(blob);a.download="incidentrail-session.json";
   a.click();setTimeout(()=>URL.revokeObjectURL(a.href),5000);notice.textContent="";
  }catch{notice.textContent=t("保存できません。検索条件、8 MiB の上限、SHA-256 対応を確認してください。","Check filters, the 8 MiB limit and SHA-256 support.")}
 }
 upload.onchange=async()=>{
  const file=upload.files[0];if(!file)return;
  upload.value="";
  try{
   check(file.size<=limit);
   restore(JSON.parse(await file.text()),await identify(),()=>confirm(t(
    "検索・メモ・注釈・ピンを置き換え、設定差分をクリアします。再開しますか？",
    "Replace searches, notes, findings and pins, and clear the config comparison?")));
  }catch{notice.textContent=t("同一レポートの JSON（8 MiB まで）と SHA-256 対応を確認してください。","Check the report, session JSON (8 MiB maximum) and SHA-256 support.")}
 };

 // Structural JSON comparison. Terraform resource addresses are stable across
 // changes in order. No configuration text is included in session snapshots.
 const config=box("デプロイ前後の設定差分|Deployment configuration changes","server");
 config.classList.add("ws-config");
 config.append(label("p","比較する JSON を選びます。Terraform show -json にも対応。設定ファイルは保存しません。キーや値に機密情報が含まれる場合があります。差分だけでは原因を確定できません。|Choose JSON snapshots, including Terraform show -json. Files are not saved. Keys and values may be sensitive. Differences alone do not establish a cause.","muted"));
 const inputs=el("div","ws-columns"),controls=el("div","flex"),rows=el("div"),state=el("p","muted");
 const before=field(inputs,"configBefore","変更前|Before","file"),after=field(inputs,"configAfter","変更後|After","file");
 before.accept=after.accept=".json,.tfstate,application/json";
 const reveal=action("revealConfig","値を表示|Show values",()=>{
  reveal.setAttribute("aria-pressed",String(!on("revealConfig")));drawDiff();
 });
 const prev=action("previousDiff","前へ|Previous",()=>{offset-=40;drawDiff()},"left");
 const next=action("nextDiff","次へ|Next",()=>{offset+=40;drawDiff()},"right");
 const clear=action("clearConfig","クリア|Clear",()=>clearDiff(),"reset");
 controls.append(action("compareConfig","比較|Compare",loadDiff),reveal,clear,el("div","grow"),prev,next);
 state.role="status";rows.id="configChanges";config.append(inputs,controls,state,rows);
 let delta=null,offset=0,revision=0;
 function flatten(text){
  const data=JSON.parse(text),paths=new Map();
  let count=0;
  function walk(node,path,depth){
   check(++count<=25000&&depth<=32&&path.length<=1024);
   if(typeof node==="number")check(Number.isFinite(node)&&(!Number.isInteger(node)||Number.isSafeInteger(node)));
   const object=node!==null&&typeof node==="object";
   const keys=object?Object.keys(node):[];
   if(!keys.length){
    paths.set(path,JSON.stringify(node));return;
   }
   // The marker distinguishes an array from an object with numeric keys.
   const list=Array.isArray(node);
   let addressed=false;
   if(list&&/^\/(planned_values|values)\/root_module\/(child_modules\/[^/]+\/)*(resources|child_modules)$|^\/resource_changes$/.test(path)){
    addressed=node.every(r=>typeof r?.address==="string");
    if(addressed)check(new Set(node.map(r=>r.address)).size===keys.length);
   }
   for(const key of keys){
    const segment=addressed?node[key].address:key;
    const part=segment.replaceAll("~","~0").replaceAll("/","~1");
    walk(node[key],path+"/"+(list?(addressed?"~a":"~i"):"")+part,depth+1);
   }
  }
  walk(data,"",0);return paths;
 }
 function compare(a,b){
  const left=flatten(a),right=flatten(b);
  return [...new Set([...left.keys(),...right.keys()])].sort()
   .filter(path=>left.get(path)!==right.get(path)).map(path=>[path,left.get(path),right.get(path)]);
 }
 function clearDiff(reset=true){
  if(reset)before.value=after.value="";
  revision++;delta=null;offset=0;reveal.setAttribute("aria-pressed","false");drawDiff();
 }
 function drawDiff(){
  rows.replaceChildren();state.textContent="";
  reveal.disabled=!delta?.length;prev.disabled=!offset;next.disabled=offset+40>=(delta?.length||0);
  if(!delta)return;
  const a=delta.filter(([,v])=>v===undefined).length,b=delta.filter(([,,v])=>v===undefined).length;
  state.textContent=t("追加 ","Added ")+a+t(" · 削除 "," · Removed ")+b+t(" · 変更 "," · Changed ")+(delta.length-a-b)
   +(delta.length?"　"+(offset+1)+"–"+Math.min(offset+40,delta.length)+" / "+delta.length:"");
  const show=v=>v===undefined?"—":!on("revealConfig")?"•••":v.length>512?v.slice(0,512)+"…":v;
  for(const [path,a,b] of delta.slice(offset,offset+40)){
   const row=el("div","ws-item ws-delta"),title=el("div");
   const [cls,word]=a===undefined?["green","追加|Added"]:b===undefined?["red","削除|Removed"]:["yellow","変更|Changed"];
   title.append(label("strong",word,cls),el("span","mono",path||"$"));
   row.append(title,el("span","mono",t("前 ","Before ")+show(a)),el("span","mono",t("後 ","After ")+show(b)));
   rows.append(row);
  }
 }
 function previewDiff(beforeText,afterText){
  delta=compare(beforeText,afterText);offset=0;reveal.setAttribute("aria-pressed","false");drawDiff();
 }
 async function loadDiff(){
  clearDiff(false);const current=revision;
  try{
   const files=[before.files[0],after.files[0]];
   check(files.every(f=>f&&f.size<=2*1024*1024));
   const texts=await Promise.all(files.map(f=>f.text()));
   if(current!==revision)return;
   previewDiff(...texts);
  }catch{
   if(current===revision)state.textContent=t("JSON を 2 つ指定してください（各 2 MiB・25,000 要素・深さ 32 まで）。","Check both JSON files (each up to 2 MiB, 25,000 nodes, depth 32).");
  }
 }
 before.onchange=after.onchange=()=>clearDiff(false);clearDiff();
 return {snapshot,restore,previewDiff,setContext};
})();
