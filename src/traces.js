// Keep the trace index independent of the timeline's viewport and filters.
(() => {
 const groups=stats.traces||[],index=new Map();
 for(const group of groups){
  for(const id of group.ids){
   if(!index.has(id))index.set(id,[]);
   index.get(id).push(group);
  }
 }
 const nav=el("button"),label=el("span"),root=el("section");
 nav.dataset.tab=root.id="traces";root.hidden=true;
 label.dataset.t="トレース|Traces";nav.append(icon("trail"),label);
 document.querySelector('[data-tab="diagnostics"]').before(nav);
 $("diagnostics").before(root);
 const style=el("style");
 style.textContent=[
  "#traces .trace-layout{display:grid;grid-template-columns:minmax(240px,1fr) minmax(0,2fr);gap:16px}",
  "#traces .trace-layout>*{min-width:0}",
  "#traces .trace-columns{max-height:64vh;overflow:auto;padding:8px}",
  "#traces .trace-entry{display:block;text-align:left;width:100%;white-space:normal;padding:8px 10px;background:transparent;margin-bottom:4px;border-color:transparent}",
  "#traces .trace-entry:hover,#traces .trace-entry.on{background:var(--card);border-color:var(--stroke)}",
  "#traces .trace-entry.on{box-shadow:inset 3px 0 var(--accent)}",
  "#traces .trace-entry .mono{overflow-wrap:anywhere}",
  "#traces .trace-path{border-left:2px solid var(--stroke);padding:7px 10px 12px 14px;margin:0 10px;position:relative}",
  "#traces .trace-path:before{content:'';position:absolute;top:19px;left:-5px;background:currentColor;width:8px;height:8px;border-radius:50%}",
  "#traces .trace-path p{color:var(--light);margin:4px 0}",
  "@media(max-width:800px){#traces .trace-layout{grid-template-columns:1fr}#traces .trace-list{max-height:27vh}}"
 ].join("\n");
 document.head.append(style);
 const search=el("input","grow"),type=el("select"),bar=el("div","flex"),count=el("span","muted"),
       layout=el("div","trace-layout"),list=el("div","panel trace-columns trace-list"),
       path=el("div","panel trace-columns"),help=el("p","muted");
 search.type="search";search.id="traceSearch";type.id="traceType";
 type.add(new Option("",""));type.add(new Option("Trace ID","trace_id"));type.add(new Option("Request ID","request_id"));
 bar.append(search,type,count);layout.append(list,path);
 bar.style.marginBottom=help.style.marginBottom="12px";root.append(bar,help,layout);
 const kind=g=>g.field==="trace_id"?"Trace ID":"Request ID";
 const partition=g=>"env "+value(g.env)+" · "+t("アカウント ","account ")+value(g.account);
 let chosen=null;
 function show(g){
  path.replaceChildren();
  if(!g){path.append(el("div","empty",t("該当データなし","No matching data")));return}
  const title=el("div","pad");title.append(el("h2","",kind(g)),el("p","mono",g.id),el("p","muted",partition(g)));
  path.append(title);
  moreRows(path,g.ids,id=>{
   const e=byId.get(id);if(!e)return;
   const row=el("article","trace-path "+category(e)),heading=el("div","flex");
   const service=e.tags?.service||e.service||e.format;
   heading.append(ref(id),el("strong","",service),el("span","mono muted",exact(e,true)),
    el("span","muted",e.source+" · "+e.line));
   if(e.status)heading.append(el("span","chip","HTTP "+e.status));
   const resources=[...new Set((e.resources||[]).map(r=>r.kind+" · "+r.id))];
   const context=[e.tags?.version,e.tags?.span_id?"span "+e.tags.span_id:null,...resources].filter(Boolean);
   row.append(heading,el("p","",(e.message||e.kind||"").slice(0,320)),el("div","muted",context.join(" / ")));
   path.append(row);
  });
 }
 function render(){
  search.placeholder=t("識別子で検索","Find an identifier");search.setAttribute("aria-label",search.placeholder);
  type.options[0].text=t("全識別子","All identifiers");type.setAttribute("aria-label",type.options[0].text);
  help.textContent=t("保持した全イベントを識別子の種類・環境・アカウントで照合。時系列は観測順を示し、呼び出し順や因果関係を確定しません。","All retained events, grouped by ID type, environment and account. Time order alone cannot establish call order or causation.");
  const q=search.value.trim().toLowerCase();
  const items=groups.filter(g=>(!type.value||type.value===g.field)&&g.id.toLowerCase().includes(q));
  count.textContent=num(items.length)+" / "+num(groups.length);
  if(!items.includes(chosen))chosen=items[0];
  list.replaceChildren();
  moreRows(list,items,g=>{
   const b=el("button","trace-entry"+(g===chosen?" on":""));
   const heading=el("div","flex");
   heading.append(el("span","muted",kind(g)),el("span","chip",num(g.ids.length)));
   if(g.errors)heading.append(el("strong","red",num(g.errors)+t(" エラー"," errors")));
   b.append(heading,el("p","mono",g.id),el("span","muted",partition(g)));
   b.onclick=()=>{
    chosen=g;list.querySelector(".on")?.classList.remove("on");b.classList.add("on");show(g);path.scrollTop=0;
    if(innerWidth<=800)path.scrollIntoView({block:"nearest"});
   };
   list.append(b);
  });
  show(chosen);
 }
 search.oninput=type.onchange=render;
 nav.addEventListener("click",render);
 for(const selector of ["language","zone","precision"])$(selector).addEventListener("change",()=>{if(!root.hidden)render()});
 // The detail drawer may be opened from any tab, including evidence links.
 const links=el("div","flex");links.id="traceLinks";$("eventFields").after(links);
 new MutationObserver(()=>{
  links.replaceChildren();
  for(const g of index.get(active?.id)||[]){
   const b=el("button","",kind(g)+" · "+num(g.ids.length));
   b.onclick=()=>{
    $("detail").close();chosen=g;search.value=g.id;type.value=g.field;
    nav.click();root.scrollIntoView({block:"nearest"});
   };
   links.append(b);
  }
 }).observe($("eventId"),{childList:true});
})();
