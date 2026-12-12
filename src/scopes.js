(() => {
 const data=stats.scopes,groups=data.groups;
 if(groups.length<2)return;
 const root=el("section"),nav=el("button"),label=el("span"),pick=el("select"),body=el("div");
 nav.dataset.tab=root.id="scopes";root.hidden=true;label.dataset.t="アカウント|Accounts";
 nav.append(icon("trend"),label);document.querySelector('[data-tab="diagnostics"]').before(nav);
 $("diagnostics").before(root);pick.id="scopeSelect";pick.style.maxWidth="100%";root.append(pick,body);
 const name=g=>[g.env,g.account,g.region].map(v=>v||t("未設定","Unknown")).join(" / ");
 function render(){
 const old=pick.value;pick.replaceChildren(new Option(t("全環境","All scopes"),""));
 groups.forEach((g,i)=>pick.add(new Option(name(g),String(i))));pick.value=old;body.replaceChildren();
 const groupBox=panel(body,t("環境・アカウント・リージョン別の観測","Observations by environment, account and region"));
 const test=i=>old===""||String(i)===old;
 moreRows(groupBox,groups.filter((_,i)=>test(i)),g=>{
  const row=el("article");row.style.cssText="border-top:1px solid var(--stroke);padding:12px 0;overflow-wrap:anywhere";
  row.append(el("strong","",name(g)),el("p","muted",g.services.join(" · ")),el("p","",t("エラー ","Errors ")+g.errors+" / "+g.observations+" · HTTP "+t("失敗 ","failures ")+g.failed+" / "+g.requests));
  g.evidence.forEach(id=>row.append(ref(id)));groupBox.append(row);
 },12);
 const flow=panel(body,t("境界をまたぐ親子スパン","Cross-boundary parent and child spans"));
 flow.append(el("p","muted",t("同じ環境と Trace ID の親子を照合。集計は境界ごとに維持します。","Matched within one environment and trace. Counts remain separate.")+" "+data.handoffs.length+" / "+data.total_handoffs+" · "+t("親が曖昧 ","Ambiguous parents ")+data.ambiguous));
 moreRows(flow,data.handoffs.filter(h=>test(h.from)||test(h.to)),h=>{
 const line=el("div","flex");line.style.cssText="padding:12px 0;overflow-wrap:anywhere;border-top:1px solid var(--stroke)";
 line.append(ref(h.parent),el("span","",h.caller+" · "+name(groups[h.from])),el("strong","","→"),ref(h.child),el("span","",h.callee+" · "+name(groups[h.to])),el("small","muted",h.trace_id));flow.append(line);
 },20)
 }
 nav.addEventListener("click",render);pick.onchange=render;$("language").addEventListener("change",()=>{if(!root.hidden)render()});
})();
