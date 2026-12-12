// Five views share a scope selector. Only masked report fields reach text nodes.
(() => {
 const report=stats.investigation;
 if(!report)return;
 const nav=el("button"),label=el("span"),root=el("section");
 nav.dataset.tab=root.id="investigation";root.hidden=true;
 label.dataset.t="原因調査|Investigation";
 nav.append(icon("trend"),label);
 document.querySelector('[data-tab="diagnostics"]').before(nav);
 $("diagnostics").before(root);
 const css=el("style");
 css.textContent=[
  "#investigation .inv-controls{margin-bottom:14px}",
  "#investigation article{display:grid;gap:9px;padding:16px 0;border-top:1px solid var(--stroke);grid-template-columns:minmax(0,1fr)}",
  "#investigation article button{min-height:26px;padding:2px 7px;white-space:normal}",
  "#investigation article strong{font-size:15px}",
  "#investigation .inv-node{display:grid;gap:3px;padding:10px 14px;max-width:100%;border-radius:8px;border:1px solid var(--stroke);background:var(--card)}",
  "#investigation .inv-evidence{gap:5px}",
  "#investigation .inv-template{color:var(--light);white-space:pre-wrap}",
  "#investigation .inv-measures{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,320px),1fr));gap:9px}",
  "#investigation .inv-stamp{font-size:12px;color:var(--dim)}"
 ].join("\n");
 document.head.append(css);
 const sections={
  ranking:["調査の優先順位","Investigate first"],
  dependencies:["サービス間の通信","Service dependencies"],
  episodes:["異常の発生順と範囲","Error sequence and scope"],
  comparisons:["平常時との比較","Compare with baseline"],
  patterns:["エラーパターン","Error patterns"]
 };
 const controls=el("div","flex inv-controls"),scope=el("select"),body=el("div");
 root.append(controls,body);scope.id="investigationScope";
 const key=s=>JSON.stringify([s.env,s.account,s.region]);
 const partition=s=>"env "+value(s.env)+" · "+t("アカウント ","account ")+value(s.account)+" · "+value(s.region);
 const scopes=new Map();
 for(const section in sections){
  for(const row of report[section])scopes.set(key(row),row);
 }
 let selected="ranking";
 const stamp=iso=>date(Date.parse(iso));
 const evidence=(box,ids)=>{
  const bar=el("div","flex inv-evidence");
  for(const id of ids)bar.append(ref(id));
  box.append(bar);
 };
 const resource=key=>{
  const b=el("button","green",resourceLabel(key));
  b.onclick=()=>focusResource(key);
  return b;
 };
 function node(name){
  const n=el("div","inv-node");n.append(el("strong","",name));return n;
 }
 function metrics(box,name,s){
  const n=node(name);
  n.append(el("span","inv-stamp",stamp(s.from)+" – "+stamp(s.until)),
    el("span","",num(s.events)+t(" 件中 "," events · ")+num(s.errors)+t(" エラー"," errors")),
    el("span","",t("HTTP 失敗率 ","HTTP failure rate ")+pct(s.error_rate)+" ("+num(s.failed)+" / "+num(s.requests)+")"),
    el("span","","P95 "+num(s.p95)+" ms (n="+num(s.latency_samples)+")"));
  evidence(n,s.evidence);box.append(n);
 }
 function render(){
  const saved=scope.value;
  controls.replaceChildren();body.replaceChildren();scope.replaceChildren();
  scope.add(new Option(t("全環境・全アカウント","All scopes"),""));
  scope.setAttribute("aria-label",scope.options[0].text);
  for(const [id,s] of scopes)scope.add(new Option(partition(s),id));
  scope.value=saved;
  for(const [id,text] of Object.entries(sections)){
   const b=el("button","",t(...text));
   b.dataset.investigation=id;b.setAttribute("aria-pressed",String(id===selected));
   b.onclick=()=>{selected=id;render();controls.querySelector('[aria-pressed="true"]').focus()};
   controls.append(b);
  }
  controls.append(el("div","grow"),scope);
  const rows=report[selected].filter(s=>!saved||key(s)===saved);
  const box=panel(body,t(...sections[selected])+" · "+num(rows.length));
  const w=duration(report.window_seconds*1000),gap=duration(report.proximity_seconds*1000);
  const descriptions={
   ranking:t("保持した全記録が対象です。最初の異常、繰り返し、HTTP 失敗率、関連サービスの異常、先行変更を加点します。点数は調査の目安です。","All retained data. Points reflect timing, recurrence, HTTP failures, affected dependencies and prior changes. Scores are investigative hints."),
   dependencies:t("宛先の明示と同一トレースの親子スパンは別に集計します。件数はログ観測数です。","Explicit peers and parent spans in the same trace are counted separately. Counts refer to observations."),
   episodes:t("エラーの間隔が "+gap+" 以内の区間ごとに、サービスの初出順を表示します。時刻の近さだけでは伝播を確定できません。時刻不明のエラー全体 ","First appearance per service, grouped by gaps of up to "+gap+". Timing cannot establish propagation. Total untimed errors ")+num(report.untimed_errors),
   comparisons:t("直近の異常の開始から "+w+" を、直前と前日同時刻の記録と比較します。比較期間の正常性は未確認です。","Compare "+w+" from the latest onset with the preceding interval and the same time one day earlier. The reference may also include errors."),
   patterns:t("直近のエラーまでの "+w+" と、その前の同じ長さの区間を比較します。新規は直前の区間で未観測、急増は件数が2倍以上です。","Compare "+w+" ending with the latest error against the preceding interval. New means absent from the reference. Surge means at least twice as many occurrences.")
  };
  box.append(el("p","muted",descriptions[selected]));
  if(report.totals[selected]>report[selected].length)box.append(el("p","yellow",t("表示上限を適用済み ","Output capped ")+num(report[selected].length)+" / "+num(report.totals[selected])));
  if(selected==="dependencies"&&!rows.length)box.append(el("p","muted",t("peer_service または trace_id・span_id・parent_span_id を付与してください。","Provide peer_service or trace_id, span_id and parent_span_id.")));
  const reason={
   early_error:t("初発 +1","First +1"),repeated_errors:t("複数回 +1","Repeated +1"),
   high_error_rate:t("HTTP 高失敗率 +3","High HTTP failure rate +3"),
   preceding_change:t("同じサービスの先行変更 +1","Earlier service change +1"),
   linked_errors:t("接続先・接続元でも異常 +2","Linked service affected +2")
  };
  const state={new_in_window:t("新規","New"),surge:t("急増","Surge"),other:t("その他","Other"),insufficient:t("比較データ不足","Insufficient data")};
  moreRows(box,rows,r=>{
   const card=el("article"),head=el("div","flex"),meta=el("span","inv-stamp",partition(r)+(r.format?" · "+r.format:""));
   card.append(head,meta);box.append(card);
   if(r.service)head.append(el("strong","",r.service));
   if(selected==="ranking"){
    head.prepend(el("strong","green",num(r.score)+" / 8"));
    if(r.resource_key)head.append(resource(r.resource_key));
    head.append(el("span","red",num(r.errors)+t(" エラー"," errors")),
      el("span","","HTTP "+pct(r.error_rate)+" ("+num(r.failed)+" / "+num(r.requests)+")"));
    const list=el("div","flex");r.reasons.forEach(code=>list.append(el("span","chip",reason[code])));
    card.append(list);
   }else if(selected==="dependencies"){
    head.append(node(r.from),el("strong","green","→"),node(r.to),el("span","chip",r.basis),
     el("span","",num(r.count)+t(" 記録"," records")),el("span",r.errors?"red":"muted",num(r.errors)+t(" エラー"," errors")));
   }else if(selected==="episodes"){
    head.append(el("strong","",stamp(r.start)+" – "+stamp(r.end)),el("span","",num(r.steps.length)+t(" サービス"," services")),el("span","red",num(r.errors)+t(" エラー"," errors")));
    const path=el("div","flex");card.append(path);
    moreRows(path,r.steps,s=>{
     const n=node(s.service),e=byId.get(s.id);
     n.append(el("span","mono",e?exact(e,true):stamp(s.first)),el("span","red",num(s.errors)+t(" エラー"," errors")));
     evidence(n,[s.id]);
     if(s.resources.length){
      const list=el("div","flex");
      moreRows(list,s.resources,id=>list.append(resource(id)),4);n.append(list);
     }
     path.append(n);
    },8);
   }else if(selected==="comparisons"){
    const name=r.reference==="preceding"?t("直前","Preceding"):t("前日","Previous day");
    head.append(ref(r.anchor_id),el("span",r.changes.includes("error_rate")?"red":"muted","Δ HTTP "+num(r.delta_pp)+" pp"),
     el("span",r.changes.includes("p95")?"red":"muted","Δ P95 "+num(r.delta_ms)+" ms"));
    const pair=el("div","inv-measures");metrics(pair,name,r.before);metrics(pair,t("発生後","From onset"),r.during);card.append(pair);
   }else{
    head.append(el("span",["surge","new_in_window"].includes(r.state)?"yellow":"muted",state[r.state]),
     el("span","",num(r.previous)+" → "+num(r.current)),el("span","muted",t("合計 ","Total ")+num(r.total)),
     el("span","chip",[r.kind,r.code,r.status].filter(Boolean).join(" · ")));
    if(r.from)card.append(el("span","inv-stamp",t("比較境界 ","Boundary ")+stamp(r.from)));
    if(r.template)card.append(el("div","mono inv-template",r.template));
   }
   if(r.evidence)evidence(card,r.evidence);
  },8);
 }
 scope.onchange=render;
 nav.addEventListener("click",render);
 for(const selector of ["language","zone","precision"])$(selector).addEventListener("change",()=>{if(!root.hidden)render()});
})();
