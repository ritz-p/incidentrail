// Read only Terraform identity, placement and relationship data. No imported DOM,
// path, style or SVG markup is ever attached to the report.
const topology = (() => {
 const ui = suffix => $("topo"+suffix);
 const cap = 8 * 1024 * 1024;
 const reject = () => {throw Error(t("未対応の図、重複 ID またはサイズ超過です。","Unsupported diagram, duplicate ID or size limit exceeded."))};
 function parse(text) {
  if(text.length>cap || /<!DOCTYPE|<!ENTITY|<\?xml-stylesheet/i.test(text))reject();
  const xml = new DOMParser().parseFromString(text,"application/xml");
  const root = xml.documentElement;
  if(root.localName!=="svg"||root.namespaceURI!=="http://www.w3.org/2000/svg"||xml.querySelector("parsererror"))reject();
  const cards = root.querySelectorAll("g[data-architecture-id][data-terraform-address]");
  if(!cards.length||cards.length>500)reject();
  const ids=new Map(), nodes=[], edges=[];
  // Multi-state exports namespace element and metadata ids by the state hex.
  const scope=id=>/^state-([a-f0-9]+)-/.exec(id)?.[1]||"";
  const scoped=(state,id)=>state+"|"+id;
  for(const card of cards){
   const id=card.getAttribute("data-architecture-id"),address=card.getAttribute("data-terraform-address"),state=scope(card.id);
   const key=scoped(state,id);
   if(!address||!id||address.length>1024||id.length>4096||state.length>512||ids.has(key))reject();
   let name=address;
   if(state){
    const bytes=Uint8Array.from(state.match(/../g)||[],part=>parseInt(part,16));
    name=new TextDecoder().decode(bytes)+" / "+address;
   }
   // Numeric hints drive a compact grid. Unsupported transforms cannot
   // introduce styling, navigation or arbitrary coordinates into the document.
   const header=card.getAttribute("data-presentation-header")?.trim().split(/\s+/);
   const rect=card.querySelector(":scope > rect");
   let x=Number(header?.[0]??rect?.getAttribute("x")??0),y=Number(header?.[1]??rect?.getAttribute("y")??0);
   let depth=0;
   for(let p=card;p;p=p.parentElement){
    if(++depth>100)reject();
    const a=/^translate\(\s*(-?[\d.]+)[ ,]+(-?[\d.]+)\s*\)$/.exec(p.getAttribute("transform"));
    if(a){x+=Number(a[1]);y+=Number(a[2])}
   }
   if(!Number.isFinite(x)||!Number.isFinite(y))reject();
   const n=nodes.length;
   ids.set(key,n);
   nodes.push({name,x,y,n,label:"N"+(n+1)+" · "+name});
  }
  let skipped=0;
  for(const m of root.querySelectorAll('metadata[id$="architecture-relationships"]')){
   const rows=JSON.parse(m.textContent);
   if(!Array.isArray(rows)||rows.length+edges.length+skipped>4000)reject();
   for(const row of rows){
    const a=ids.get(scoped(scope(m.id),row.from)),b=ids.get(scoped(scope(m.id),row.to));
    if(a==null||b==null||a===b)skipped++;
    else edges.push([a,b,typeof row.kind==="string"?row.kind.slice(0,80):""]);
   }
  }
  return {nodes,edges,skipped};
 }
 let diagram=null, selected=0, cursor=last, timer=null, loading=0;
 const mappings=new Map(),resources=new Map();
 function choices(){
  const key=mappings.get(selected)?.key??"",query=ui("Find").value.trim().toLowerCase();
  const list=ui("Resource");
  list.replaceChildren(new Option(t("対応なし","Unmapped"),""));
  if(key)list.append(new Option(resources.get(key),key));
  let count=0;
  for(const [k,label] of resources){
   if(k===key||!label.toLowerCase().includes(query))continue;
   if(++count<=250)list.append(new Option(label,k));
  }
  list.value=key;
  ui("Choices").textContent=num(Math.min(250,count))+" / "+num(count)+" "+t("候補","choices");
 }
 function place(){
  const {nodes,edges}=diagram,box=ui("Map");
  const sorted=[...nodes].sort((a,b)=>a.y-b.y||a.x-b.x);
  const columns=Math.min(8,Math.max(1,Math.ceil(Math.sqrt(nodes.length))));
  const lowest=Math.min(...nodes.map(n=>n.x)),highest=Math.max(...nodes.map(n=>n.x));
  const occupied=Array(columns).fill(-1);
  let row=-1,oldY=-Infinity;
  for(const node of sorted){
   if(node.y-oldY>=74){row++;oldY=node.y}
   const col=Math.round((node.x-lowest)/Math.max(1,highest-lowest)*(columns-1));
   node.left=18+col*258;
   occupied[col]=Math.max(row,occupied[col]+1);
   node.top=18+occupied[col]*128;
  }
  box.style.width=(Math.max(...nodes.map(n=>n.left))+238)+"px";
  box.style.height=(Math.max(...nodes.map(n=>n.top))+114)+"px";
  const svg=document.createElementNS("http://www.w3.org/2000/svg","svg");
  svg.style.width="100%";svg.style.height="100%";
  svg.setAttribute("aria-hidden","true");
  for(const [a,b] of edges){
   const line=document.createElementNS(svg.namespaceURI,"line");
   for(const [key,v] of [["x1",nodes[a].left+110],["x2",nodes[b].left+110],["y1",nodes[a].top+48],["y2",nodes[b].top+48]])line.setAttribute(key,String(v));
   svg.append(line);
  }
  box.replaceChildren(svg);
  ui("Node").replaceChildren();
  for(const node of nodes){
   const btn=el("button");node.btn=btn;btn.title=node.label;
   btn.style.left=node.left+"px";btn.style.top=node.top+"px";
   btn.append(el("span","mono muted",node.label),el("strong"),el("span","mono"));
   btn.onclick=()=>select(node.n);
   ui("Node").append(new Option(node.label,String(node.n)));box.append(btn);
  }
  ui("Scroll").scrollTop=ui("Scroll").scrollLeft=0;
 }
 // Index only mapped resources. Binary search keeps playback independent of
 // the number of events within a selected time window.
 function series(key){
  const rows=[],requests=[0],failures=[0],errors=[0];
  for(const e of allTimed){
   if(!e.resources?.some(r=>r.key===key))continue;
   rows.push(e);
   requests.push(requests.at(-1)+Number(e.status>=100&&e.status<=599));
   failures.push(failures.at(-1)+Number(e.status>=400&&e.status<=599));
   errors.push(errors.at(-1)+Number(isError(e)));
  }
  return {rows,requests,failures,errors,key};
 }
 function offset(rows,ms){
  let lo=0,hi=rows.length;
  while(lo<hi){const mid=(lo+hi)>>1;if(rows[mid].ms<ms)lo=mid+1;else hi=mid}
  return lo;
 }
 function period(){
  const span=Number(ui("Window").value);
  return {from:span?cursor+1-span:first,to:cursor+1};
 }
 function counts(s,from,to){
  const i=offset(s.rows,from),j=offset(s.rows,to);
  const requests=s.requests[j]-s.requests[i],failed=s.failures[j]-s.failures[i];
  return {i,j,total:j-i,requests,failed,rate:requests?100*failed/requests:null,errors:s.errors[j]-s.errors[i]};
 }
 function render(){
  if(!diagram)return;
  const {from,to}=period();
  let linked=0;
  ui("Cursor").value=String(cursor-first);
  if(document.activeElement!==ui("Time"))ui("Time").value=allTimed.length?local(cursor):"";
  ui("Zone").textContent=tz;
  ui("Play").textContent=timer?t("一時停止","Pause"):t("再生","Play");
  ui("Play").disabled=first===last;
  ui("Resource").options[0].text=t("対応なし","Unmapped");
  ui("Export").disabled=!mappings.size||!allTimed.length;
  for(const node of diagram.nodes){
   const {btn,n}=node,s=mappings.get(n),c=s&&counts(s,from,to);
   if(c?.total)linked++;
   const colour=c?.errors?(c.rate>=5?"red":"yellow"):c?.total?"green":"muted";
   btn.style.borderLeftColor="var(--"+({red:"error",yellow:"warn",green:"accent",muted:"dim"})[colour]+")";
   btn.setAttribute("aria-pressed",String(selected===n));
   btn.children[1].textContent=s?resources.get(s.key):t("対応なし","Unmapped");
   btn.children[2].className="mono "+colour;
   btn.children[2].textContent=!s?"—":!c.total?t("観測なし","No observations"):c.requests?
    "HTTP "+num(c.failed)+"/"+num(c.requests)+" · "+pct(c.rate)+(c.errors>c.failed?" ⚠":""):
    t("エラー ","Errors ")+num(c.errors)+"/"+num(c.total);
  }
  ui("Summary").textContent=t("対応済み ","Mapped ")+mappings.size+"/"+diagram.nodes.length+" · "+t("期間内の観測あり ","Observed ")+linked+
   " · "+t("静的な線 ","Static links ")+diagram.edges.length+" · "+t("線の省略 ","Skipped links ")+diagram.skipped+
   " · "+t("時刻不明を除外 ","Untimed excluded ")+num(events.length-allTimed.length);
  const s=mappings.get(selected),metrics=ui("Metrics"),evidence=ui("Evidence");
  metrics.replaceChildren();evidence.replaceChildren();ui("Drill").disabled=!s;
  if(!s)return;
  const cur=counts(s,from,to),prev=counts(s,from-(to-from),from);
  lineItem(metrics,t("イベント数","Events"),num(cur.total));
  lineItem(metrics,t("エラーイベント","Error events"),num(cur.errors));
  lineItem(metrics,t("HTTP 失敗 / 総数","HTTP failed / total"),num(cur.failed)+" / "+num(cur.requests));
  lineItem(metrics,t("HTTP エラー率","HTTP error rate"),pct(cur.rate));
  if(Number(ui("Window").value))lineItem(metrics,t("直前の同じ長さの期間","Previous equal window"),pct(prev.rate)+" (n="+num(prev.requests)+")");
  if(cur.total){
   evidence.append(el("span","muted",t("直近の記録","Latest evidence")));
   for(let i=cur.j-1;i>=Math.max(cur.i,cur.j-5);i--){
    const e=s.rows[i],btn=ref(e.id);
    if(isError(e))btn.classList.add("red");
    btn.addEventListener("click",stop);
    evidence.append(btn);
   }
  }
 }
 function adjacent(){
  const related=ui("Related");
  related.replaceChildren();
  const seen=new Set();
  for(const [a,b,kind] of diagram.edges){
   if(a!==selected&&b!==selected)continue;
   const other=a===selected?b:a;
   if(seen.has(other))continue;
   seen.add(other);
   if(seen.size===1)related.append(el("span","muted",t("構成上の隣接","Static neighbors")));
   const jump=el("button","mono","N"+(other+1));
   jump.title=diagram.nodes[other].label+" · "+kind;
   jump.onclick=()=>{select(other);diagram.nodes[other].btn.scrollIntoView({block:"nearest",inline:"nearest"})};
   related.append(jump);
  }
 }
 function select(n){
  selected=n;
  ui("Node").value=String(n);
  ui("Name").textContent=diagram.nodes[n].label;
  ui("Find").value="";choices();adjacent();
  ui("Error").textContent="";
  render();
 }
 function bind(key){
  if(key&&!resources.has(key))reject();
  if(key&&[...mappings].some(([index,item])=>index!==selected&&item.key===key)){
   ui("Error").textContent=t("このリソースは別のノードに割り当て済みです。","Resource already linked to another node.");
   choices();return;
  }
  mappings.delete(selected);
  if(key)mappings.set(selected,series(key));
  select(selected);
 }
 function stop(){
  if(timer)clearInterval(timer);
  timer=null;
  if(diagram)ui("Play").textContent=t("再生","Play");
 }
 function clear(){
  stop();loading++;diagram=null;resources.clear();mappings.clear();
  for(const id of ["Node","Name","Resource","Map","Metrics","Evidence","Error","Summary","Choices","Related"])ui(id).replaceChildren();
  ui("Find").value="";
  ui("Body").hidden=ui("Clear").hidden=true;ui("Help").hidden=false;
 }
 function load(text){
  clear();
  diagram=parse(text);
  diagram.id=Array.from(crypto.getRandomValues(new Uint32Array(4)),v=>v.toString(16).padStart(8,"0")).join("");
  ui("Body").hidden=ui("Clear").hidden=false;ui("Help").hidden=true;
  for(const e of events)for(const r of e.resources||[]){
   if(!resources.has(r.key))resources.set(r.key,[r.key,r.kind,r.id,e.tags?.env,e.account,e.region].filter(Boolean).join(" · "));
  }
  ui("Cursor").min="0";ui("Cursor").max=String(last-first);
  ui("Cursor").disabled=ui("Time").disabled=!allTimed.length;
  cursor=last;place();select(0);
 }
 // Export counts with diagram-local ordinals only, even for unmasked logs.
 function aggregate(){
  const {from,to}=period();
  const result={schema:"incidentrail.overlay/1",diagram_id:diagram.id,resources:[],buckets:[],events:[]};
  for(const [n,s] of mappings){
   const {requests,failed,total,errors}=counts(s,from,to),key="r"+(n+1);
   result.resources.push({resource_key:key,target:"N"+(n+1),match:"explicit"});
   result.buckets.push({resource_key:key,from:new Date(from).toISOString(),to:new Date(to).toISOString(),
    requests,failed,total,errors,coverage:report.truncated||report.failed||events.length!==allTimed.length?"partial":"unknown"});
  }
  return result;
 }
 ui("Load").onclick=()=>ui("File").click();
 ui("Clear").onclick=clear;
 ui("File").onchange=async()=>{
  const file=ui("File").files[0];ui("File").value="";
  if(!file)return;
  clear();const ticket=loading;
  try{
   if(file.size>cap)reject();
   const text=await file.text();
   if(ticket===loading)load(text);
  }catch{
   ui("Error").textContent=t("SVG を読み込めません。形式、重複 ID、上限 (8 MiB / 500 ノード) を確認してください。","Check SVG format, duplicate IDs and limits (8 MiB / 500 nodes).");
  }
 };
 ui("Node").onchange=()=>{
  select(Number(ui("Node").value));
  diagram.nodes[selected].btn.scrollIntoView({block:"nearest",inline:"nearest"});
 };
 ui("Resource").onchange=()=>bind(ui("Resource").value);
 ui("Find").oninput=choices;
 ui("Window").onchange=render;
 ui("Cursor").oninput=()=>{stop();cursor=first+Number(ui("Cursor").value);render()};
 ui("Time").onchange=()=>{
  stop();const raw=ui("Time").value;
  const time=Number.isFinite(Date.parse(raw+"Z"))?parseLocal(raw):NaN;
  if(!Number.isFinite(time)||time<first||time>last){
   ui("Error").textContent=t("期間内の時刻を指定してください。","Choose a time within the report.");
   ui("Time").value=local(cursor);return;
  }
  ui("Error").textContent="";cursor=time;render();
 };
 ui("Play").onclick=()=>{
  if(timer){stop();return}
  if(cursor>=last)cursor=first;
  timer=setInterval(()=>{
   cursor=Math.min(last,cursor+250*Number(ui("Speed").value));
   if(cursor===last)stop();
   render();
  },250);
  render();
 };
 ui("Drill").onclick=()=>{stop();focusResource(mappings.get(selected).key)};
 ui("Export").onclick=()=>{
  const blob=new Blob([JSON.stringify(aggregate(),null,2)],{type:"application/json"});
  const a=el("a");a.download="incidentrail-overlay.json";a.href=URL.createObjectURL(blob);
  a.click();setTimeout(()=>URL.revokeObjectURL(a.href),2000);
 };
 for(const id of ["language","zone"])$(id).addEventListener("change",()=>{if(diagram){choices();adjacent();render()}});
 document.querySelectorAll("[data-tab]").forEach(b=>b.addEventListener("click",stop));
 return {load,clear,aggregate,parse};
})();
