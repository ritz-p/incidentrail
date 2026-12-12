// Compare like-for-like HTTP observations across versions and deploy windows.
(() => {
 const data=stats.versions;
 const nav=el("button"),label=el("span"),root=el("section");
 nav.dataset.tab=root.id="versions";root.hidden=true;
 label.dataset.t="バージョン|Versions";nav.append(icon("trend"),label);
 document.querySelector('[data-tab="diagnostics"]').before(nav);
 $("diagnostics").before(root);
 const style=el("style");
 style.textContent=[
  "#versions .version-row{display:grid;grid-template-columns:minmax(7em,1.6fr) repeat(3,minmax(80px,1fr)) minmax(110px,2fr);align-items:center;gap:12px;padding:10px 0;border-bottom:1px solid var(--stroke)}",
  "#versions .version-row>div{min-width:0}",
  "#versions .version-row small{display:block;color:var(--dim);font-size:12px;line-height:1.6}",
  "#versions .version-row button{min-height:25px;padding:2px 6px;margin:2px}",
  "#versions .version-row strong{display:block;font-size:15px}",
  "#versions article{padding:16px 0 4px}",
  "#versions .panel{margin:14px 0}",
  "@media(max-width:730px){#versions .version-row{grid-template-columns:repeat(3,minmax(0,1fr));gap:4px 10px}#versions .version-row>div:first-child,#versions .version-row>div:last-child{grid-column:1/-1}}"
 ].join("\n");
 document.head.append(style);
 const service=el("select"),help=el("p","muted"),controls=el("div","flex"),body=el("div");
 service.id="versionService";service.add(new Option("",""));
 const names=new Set([...data.groups.map(g=>g.service),...data.deployments.map(d=>d.scope.service)]);
 for(const name of [...names].sort())if(name)service.add(new Option(name,name));
 controls.append(service,help);root.append(controls,body);
 const scopeText=s=>[value(s.service),"env "+value(s.env),t("アカウント ","account ")+value(s.account),value(s.region),value(s.format)].join(" · ");
 function metrics(box,label,m,title){
  const line=el("div","version-row");
  const field=(name,v,c="")=>{
   const entry=el("div");entry.append(el("small","",name),el("strong",c,v));line.append(entry);
  };
  field(label,title);
  field(t("失敗 / HTTP","Failed / HTTP"),num(m.failed)+" / "+num(m.requests));
  field(t("エラー率","Error rate"),pct(m.error_rate),m.failed?"red":"");
  field("P95 · ms (n="+num(m.latency_samples)+")",num(m.p95_ms,3));
  const evidence=el("div");
  if(m.evidence.length)evidence.append(el("small","",t("根拠の例","Evidence samples")));
  m.evidence.forEach(id=>evidence.append(ref(id)));
  line.append(evidence);box.append(line);
 }
 function render(){
  service.options[0].text=t("全サービス","All services");service.setAttribute("aria-label",service.options[0].text);
  help.textContent=t("保持した全 HTTP 記録が対象です。異なる形式は分けて集計し、バージョンがない記録は推測しません。","All retained HTTP observations, split by format. Missing versions are never inferred.");
  body.replaceChildren();
  const versions=panel(body,t("バージョン別の比較","Compare versions"));
  const include=s=>!service.value||s.service===service.value;
  const groups=data.groups.filter(include);
  moreRows(versions,groups,g=>{
   metrics(versions,scopeText(g),g.metrics,g.version??t("バージョン不明","Unknown version"));
  },12);
  if(!groups.length)versions.append(el("p","muted",t("比較するには HTTP 記録に version タグを付けてください。","Supply version tags on HTTP records to enable comparisons.")));
  const changes=panel(body,t("デプロイとロールバックの前後","Deployment and rollback windows"),"trail");
  changes.append(el("p","muted",t("片側の比較幅 ","Window on each side ")+duration(data.window_seconds*1000)+t("。すべてのバージョンを含み、因果関係は未確認です。空欄は未観測です。",". Includes all versions. Timing does not prove causation. Dashes mean no observations.")));
  if(data.untimed_deployments)changes.append(el("p","yellow",t("時刻不明で比較できない変更 ","Untimed changes excluded ")+num(data.untimed_deployments)));
  if(data.truncated)changes.append(el("p","yellow",t("比較は先頭 128 件のみです。","Only the first 128 comparisons are included.")));
  moreRows(changes,data.deployments.filter(d=>include(d.scope)),d=>{
   const article=el("article"),heading=el("div","flex"),e=byId.get(d.id);
   const change=d.delta_pp==null?"—":(d.delta_pp>0?"+":"")+num(d.delta_pp,3)+" pp";
   heading.append(ref(d.id),el("strong","",e?.kind||""),el("span","mono",e?exact(e,true):"—"),el("span","muted",scopeText(d.scope)),
      el("div","grow"),el("strong",d.delta_pp>0?"red":d.delta_pp<0?"green":"muted","Δ "+change));
   article.append(heading);
   metrics(article,t("変更前 · 開始時刻","Before · from"),d.before,date(Date.parse(d.from)));
   metrics(article,t("変更後 · 終了時刻（含まず）","After · until (exclusive)"),d.after,date(Date.parse(d.to)));
   changes.append(article);
  },8);
 }
 service.onchange=render;
 nav.addEventListener("click",render);
 for(const selector of ["language","zone","precision"])$(selector).addEventListener("change",()=>{if(!root.hidden)render()});
})();
