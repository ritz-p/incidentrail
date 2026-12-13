// Diagnostics operate on the retained report. No clocks or event IDs are modified.
(() => {
 const data=stats.diagnosis;
 if(!data)return;
 const nav=el("button"),label=el("span"),root=el("section");
 nav.dataset.tab=root.id="diagnosis";root.hidden=true;
 label.dataset.t="障害診断|Diagnosis";nav.append(icon("lanes"),label);
 document.querySelector('[data-tab="diagnostics"]').before(nav);
 $("diagnostics").before(root);
 const css=el("style");
 css.textContent=[
  "#diagnosis .dx-controls{margin-bottom:12px;gap:6px}",
  "#diagnosis article{display:grid;grid-template-columns:minmax(0,1fr);gap:8px;border-top:1px solid var(--stroke);padding:13px 0}",
  "#diagnosis .dx-name{font-size:15px;font-weight:600}",
  "#diagnosis article button{min-height:26px;padding:2px 7px;white-space:normal}",
  "#diagnosis .dx-cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(190px,100%),1fr));gap:8px;margin-bottom:13px}",
  "#diagnosis .dx-cards>div{padding:12px;border:1px solid var(--stroke);border-radius:8px;background:var(--card)}",
  "#diagnosis .dx-cards strong{display:block;font-size:20px}",
  "#diagnosis .dx-meter{height:5px;background:var(--stroke);overflow:hidden;border-radius:6px;margin-top:6px}",
  "#diagnosis .dx-meter b{display:block;height:100%;background:var(--accent)}",
  "#diagnosis .dx-spark{display:flex;gap:3px;align-items:end;height:48px;max-width:450px}",
  "#diagnosis .dx-spark i{background:var(--dim);min-width:0;flex:1;border-radius:2px 2px 0 0}",
  "#diagnosis .dx-spark i:last-child{background:var(--accent)}",
  "#diagnosis .dx-spark i:last-child.red{background:var(--error)}",
  "#diagnosis .flex>*{min-width:0}"
 ].join("\n");
 document.head.append(css);
 const controls=el("div","flex dx-controls"),scope=el("select"),body=el("div");
 scope.id="diagnosisScope";root.append(controls,body);
 const sections={
  origins:["発生源の候補","Origin candidates"],blast:["影響範囲","Blast radius"],
  requests:["リクエスト","Requests"],signals:["変化点","Change points"],
  incidents:["障害の分離","Incidents"],gaps:["ログの空白","Log gaps"],
  offsets:["時刻差","Clock offsets"],coverage:["データ充足率","Coverage"]
 };
 let selected="origins",area=0;
 const when=iso=>iso?date(Date.parse(iso)):"—";
 const ratio=(n,total)=>num(n)+" / "+num(total);
 const small=(s,c="muted")=>el("span",c,s);
 const title=s=>el("strong","dx-name",s);
 function resource(key){
  const b=el("button","green",resourceLabel(key));b.onclick=()=>focusResource(key);return b;
 }
 function evidence(box,ids,name=t("根拠","Evidence")){
  if(!ids.length)return;
  const list=el("div","flex dx-links");list.append(small(name));
  moreRows(list,ids,id=>list.append(ref(id)),8);box.append(list);
 }
 function cards(box,items){
  const grid=el("div","dx-cards");
  for(const [name,v,progress] of items){
   const card=el("div");card.append(small(name),el("strong","",v));
   if(progress!=null){
    const meter=el("div","dx-meter"),fill=el("b");
    fill.style.width=Math.min(100,Math.max(0,progress))+"%";meter.append(fill);card.append(meter);
   }
   grid.append(card);
  }
  box.append(grid);
 }
 function article(box,...entries){
  const a=el("article"),head=el("div","flex");head.append(...entries);a.append(head);box.append(a);return a;
 }
 function origins(box,s){
  const role={localized:t("異常が集中・発生源候補","Localized · possible origin"),
    small_sample:t("全件失敗・少数標本","All failed · small sample"),
    impact:t("影響を観測した経路","Affected route"),unresolved:t("発生源未特定","Unresolved")};
  const confidence={strong:t("強い","Strong"),moderate:t("中程度","Moderate"),limited:t("限定的","Limited")};
  const missing={resource:t("リソース","Resource"),peers:t("比較対象","Peers"),samples:t("標本数","Samples"),server_error:t("サーバー側エラー","Server errors"),time:t("時刻","Time")};
  const list=stats.investigation.ranking.filter(c=>c.env===s.env&&c.account===s.account&&c.region===s.region);
  box.append(el("p","muted",t("原因調査の上位候補を表示します。同種のリソースより異常の割合が高い対象を優先します。信頼度は偏りを示す根拠の強さで、原因の確率ではありません。","Leading candidates from Investigation. Localized errors take precedence. Confidence describes evidence for concentration, never the probability of causation.")));
  moreRows(box,list,c=>{
   const a=c.attribution,card=article(box,small(role[a.role],a.role==="localized"?"yellow":"chip"),
    title(c.service),small(c.format),small(t("信頼度 ","Confidence ")+confidence[a.confidence]));
   if(c.resource_key)card.firstChild.append(resource(c.resource_key));
   card.append(el("div","",t("異常率 ","Error share ")+pct(a.own_pct)+" ("+ratio(c.errors,a.observations)+") · "+
    t("ほかの同種リソース ","Peers ")+pct(a.peer_pct)+" ("+ratio(a.peer_errors,a.peer_observations)+") · "+
    t("サーバー側異常 ","Server errors ")+num(a.direct)));
   if(a.missing.length)card.append(small(t("不足 ","Missing ")+a.missing.map(k=>missing[k]).join(" / "),"yellow"));
   evidence(card,c.evidence);
   evidence(card,a.counterexamples,t("反証の手掛かり","Check counterexamples"));
  },8);
 }
 function blast(box,s){
  const b=s.blast,services=Object.entries(b.services),resources=Object.entries(b.resources);
  cards(box,[[t("異常サービス / 全体","Affected services / total"),ratio(services.length,b.total_services)],
   [t("関連リソース / 全体","Associated resources / total"),ratio(resources.length,b.total_resources)],
   [t("リソース不明の異常","Errors without a resource"),num(b.errors_without_resource)]]);
  box.append(el("p","muted",t("同じ異常が複数のリソースに関連する場合があります。異常が観測された範囲を示します。","Counts can overlap. These rows show where errors were observed.")));
  const order=(a,b)=>b[1].errors-a[1].errors;
  for(const [items,physical] of [[services,false],[resources,true]]){
   box.append(el("h3","",physical?t("リソース","Resources"):t("サービス","Services")));
   moreRows(box,items.sort(order),([key,x])=>{
    const row=article(box,physical?resource(key):title(key),small(t("異常 / 記録 ","Errors / events ")+ratio(x.errors,x.events),"red"));
    evidence(row,[x.first_error],t("初回エラー","First error"));
    if(x.first_success!=null)evidence(row,[x.first_success],"HTTP 2xx");
   },6);
  }
 }
 function requests(box,s){
  const r=s.requests;
  cards(box,[[t("失敗 / HTTP 記録","Failed / HTTP records"),ratio(r.raw_failed,r.observations)],
   [t("集約後の失敗 / 要求","Failed / requests grouped"),ratio(r.failed,r.requests)],
   [t("集約後の失敗率","Grouped failure rate"),pct(r.error_rate)],
   [t("重複した記録","Duplicate observations"),num(r.removed)],
   [t("ID 不明","Missing ID"),num(r.unidentified)],
   [t("成功と失敗の混在","Mixed outcomes"),num(r.mixed)]]);
  box.append(el("p","muted",t("同じ request_id の記録をまとめ、1 件でも 4xx・5xx なら失敗とします。ID 不明は各 1 件です。ID の再利用で過少集計する場合があります。","One group per request_id. Any 4xx or 5xx counts as a failure. Missing IDs count separately. Reused IDs can undercount requests.")));
  const input=el("input"),rows=el("div");
  input.type="search";input.placeholder=t("リクエスト ID で検索","Find request ID");input.setAttribute("aria-label",input.placeholder);
  box.append(input,rows);
  function refresh(){
   const q=input.value.trim().toLowerCase();
   rows.replaceChildren();
   const groups=q?r.members.filter(ids=>byId.get(ids[0])?.request_id?.toLowerCase().includes(q)):r.members;
   moreRows(rows,groups,ids=>{
    const e=byId.get(ids[0]);
    const codes=[...new Set(ids.map(id=>byId.get(id)?.status))].sort();
    const row=article(rows,title(value(e?.request_id)),small("HTTP "+codes.join(" / "),codes.some(x=>x>=400)?"red":"green"));
    evidence(row,ids,t("元の記録","Original records"));
   },10);
  }
  input.oninput=refresh;refresh();
 }
 function signals(box,s){
  box.append(el("p","muted",t("直前の連続した "+data.moving_windows+" 区間から基準を計算します。2 区間連続で同じしきい値を超えると変化点候補です。1 区間 ","Baseline uses "+data.moving_windows+" contiguous prior bins. Two consecutive high bins suggest a change point. Bin width ")+duration(data.window_seconds*1000)));
  moreRows(box,s.signals,p=>{
   const high=p.value>=p.threshold,b=p.baseline;
   const kind={errors:t("エラー数","Errors"),latency_ms:t("平均遅延 ms","Mean latency ms"),http_pct:t("HTTP 失敗率 %","HTTP failures %")};
   const state=p.change_point?t("変化点候補","Possible change point"):high?t("上昇","Spike"):t("最新の基準比較","Latest comparison");
   const row=article(box,title(p.service),small(p.format),small(when(p.start)),small(state,high?"yellow":"chip"),
    title(kind[p.metric]+" · "+num(p.value)),small("n="+num(p.samples)));
   const plot=el("div","dx-spark"),series=[...p.history,p.value],max=Math.max(...series,1);
   for(const v of series){
    const bar=el("i",high?"red":"");bar.style.height=Math.max(3,v/max*100)+"%";bar.title=num(v);plot.append(bar);
   }
   row.append(plot,small(t("移動平均 ","Moving mean ")+num(b.mean)+" · σ "+num(b.stddev)+" · "+t("中央値 ","Median ")+num(b.median)+" · MAD "+num(b.mad)+" · "+t("しきい値 ","Threshold ")+num(p.threshold)));
   evidence(row,p.evidence);
  },8);
 }
 function incidents(box,s){
  const r=s.incidents;
  box.append(el("p","muted",t("同じ識別子または異常の特徴が一致する記録を接続します。時間差の上限 ","Errors linked by matching identifiers or signatures. Maximum gap ")+duration(data.proximity_seconds*1000)+" · "+t("時刻不明 ","Untimed ")+num(r.untimed)));
  moreRows(box,r.items,g=>{
   const row=article(box,title(when(g.start)+" – "+when(g.end)),small(num(g.ids.length)+t(" エラー"," errors"),"red"));
   row.append(el("div","",g.services.join(" · ")));
   if(g.resources.length){
    const notes=el("div","flex");moreRows(notes,g.resources,key=>notes.append(resource(key)),6);row.append(notes);
   }
   for(const [basis,ids] of Object.entries(g.links))evidence(row,ids,basis==="signature"?t("同じ特徴","Same signature"):basis);
   evidence(row,g.ids,t("グループ内","Group members"));
  },8);
 }
 function gaps(box,s){
  box.append(el("p","muted",t("同じ入力・サービス・形式の通常間隔と比較します。停止候補には入力範囲の違いや通信量の減少も含まれます。","Compared within a source, service and format. Sparse traffic and files with different time ranges can also explain apparent stops.")));
  moreRows(box,s.gaps,g=>{
   const row=article(box,title(g.source+" · "+value(g.service)),small(g.format),small(g.open?t("停止候補","Possible stop"):t("空白","Gap"),"yellow"),title(duration(g.gap_ms)),small(t("通常 ","Typical ")+duration(g.cadence_ms)));
   row.append(small(when(g.from)+" – "+when(g.until)));
   evidence(row,g.evidence,g.open?t("最終記録と比較基準","Last record and reference"):t("前後の記録","Around gap"));
  });
 }
 function offsets(box,s){
  box.append(el("p","muted",t("同じ ID の初出時刻の差です。処理時間や取り込み遅延も含みます。自動補正は行いません。","Differences between first observations of each ID can include processing and collection delays. No automatic correction.")));
  moreRows(box,s.offsets,p=>{
   const row=article(box,title(p.source+" − "+p.reference),small(p.field),title(num(p.median_ms)+" ms"),small("MAD "+num(p.mad_ms)+" ms · n="+num(p.matches)));
   for(const ids of p.evidence)evidence(row,ids,p.reference+" / "+p.source);
  });
 }
 function coverage(box,s){
  const names={time:t("時刻","Time"),service:t("サービス","Service"),resource:t("リソース","Resource"),request_id:"Request ID",trace_id:"Trace ID",http:"HTTP",latency:t("遅延","Latency")};
  box.append(el("p","muted",t("保持した全記録に対して値が得られた比率です。形式によっては本来持たない項目があります。","Shares of retained events containing each field. Some fields may not apply to a format.")));
  for(const [key,x] of Object.entries(s.coverage)){
   const row=article(box,title(names[key]),small(ratio(x.known,s.events)),title(pct(x.pct)));
   const meter=el("div","dx-meter"),fill=el("b");fill.style.width=x.pct+"%";meter.append(fill);row.append(meter);
   if(x.missing_example!=null)evidence(row,[x.missing_example],t("欠損例","Missing example"));
  }
 }
 function render(){
  controls.replaceChildren();body.replaceChildren();scope.replaceChildren();
  scope.setAttribute("aria-label",t("環境・アカウント・リージョン","Environment, account and region"));
  data.areas.forEach((s,i)=>scope.add(new Option("env "+value(s.env)+" · "+t("アカウント ","account ")+value(s.account)+" · "+value(s.region),i)));
  scope.value=String(area);controls.append(scope);
  for(const [key,text] of Object.entries(sections)){
   const b=el("button","",t(...text));b.dataset.diagnosis=key;
   b.setAttribute("aria-pressed",String(key===selected));
   b.onclick=()=>{selected=key;render();controls.querySelector('[aria-pressed="true"]').focus()};
   controls.append(b);
  }
  const box=panel(body,t(...sections[selected])),s=data.areas[area];
  if(!s){box.append(el("p","empty",t("該当データなし","No matching data")));return}
  box.append(small(t("保持した記録 ","Retained observations ")+num(s.events)));
  const total=selected==="incidents"?s.incidents.total:s.timing_totals[selected];
  if(total>data.limit)box.append(el("p","yellow",t("一覧の上限 ","List capped ")+ratio(data.limit,total)));
  if(selected==="origins"&&stats.investigation.totals.ranking>stats.investigation.ranking.length)box.append(el("p","yellow",t("上位 128 件の候補が対象です。","Limited to the top 128 candidates across scopes.")));
  const views={origins,blast,requests,signals,incidents,gaps,offsets,coverage};
  views[selected](box,s);
 }
 scope.onchange=()=>{area=Number(scope.value);render()};
 nav.addEventListener("click",render);
 for(const selector of ["language","zone","precision"])$(selector).addEventListener("change",()=>{if(!root.hidden)render()});
})();
