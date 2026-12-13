(() => {
 const changes=events.filter(e=>e.format==="terraform"||e.format==="github_actions");
 if(!changes.length)return;
 const nav=el("button"),label=el("span"),root=el("section");
 nav.dataset.tab=root.id="changes";root.hidden=true;
 label.dataset.t="変更履歴|Changes";nav.append(icon("trend"),label);
 document.querySelector('[data-tab="diagnostics"]').before(nav);
 $("diagnostics").before(root);
 const filter=el("input"),list=el("div");
 filter.type="search";filter.id="changeQuery";filter.style.width="100%";
 root.append(filter,list);
 function render(){
 list.replaceChildren();
 filter.placeholder=t("コミット、PR、変更項目、ファイルを検索","Find a revision, PR, field or file");
 const block=panel(list,t("構成とリリースの履歴","Infrastructure and release history"));
 block.append(el("p","muted",t("計画は適用を意味しません。前後各5分のエラーは同じ環境・アカウント・リージョン・対象サービスだけを照合します。","Plans do not confirm application. Errors within five minutes are matched on environment, account, region and application.")));
 const rows=changes.filter(e=>JSON.stringify([e.resource,e.message,e.metadata,e.tags]).toLowerCase().includes(filter.value.toLowerCase()));
 moreRows(block,rows,e=>{
  const card=el("article"),meta=e.metadata||{},app=e.tags.service;
  card.style.cssText="border-top:1px solid var(--stroke);padding:14px 0;overflow-wrap:anywhere";
  card.append(ref(e.id),el("strong",""," "+e.message),el("p","mono",exact(e,true)+" · "+[app,e.tags.env,e.account,e.region,e.resource].filter(Boolean).join(" / ")));
  const line=(name,v)=>{if(v)card.append(el("p","",name+" · "+v))};
  if(e.format==="terraform")line(t("変更項目","Changed fields"),meta.fields?.join(", "));
  else{
   line(t("実行","Run"),[meta.repository,meta.run,meta.sha].filter(Boolean).join(" / "));
   line("PR",meta.pull_requests?.map(n=>"#"+n).join(", "));
   line(t("ファイル","Files"),meta.files?.join(", "));
   if(meta.ambiguous_commit)card.append(el("p","yellow",t("コミット情報が重複しています","Ambiguous commit data")));
  }
  if(app&&Number.isFinite(e.ms)){
   const errors=events.filter(x=>x.id!==e.id&&isError(x)&&x.tags.env===e.tags.env&&x.account===e.account&&x.region===e.region&&(x.tags.service||x.service)===app&&x.ms>=e.ms-300000&&x.ms<e.ms+300000&&!["github_actions","terraform"].includes(x.format));
   for(const before of [true,false]){
    const hits=errors.filter(x=>(x.ms<e.ms)===before);
    const group=el("div","flex");group.append(el("span","muted",(before?t("変更前","Before"):t("変更後","After"))+" · "+hits.length));
    for(const x of hits.slice(0,6))group.append(ref(x.id));card.append(group);
   }
  }else card.append(el("span","muted",t("対象サービスまたは時刻が不明","Unknown application or time")));
  block.append(card);
 },15);
 }
 filter.oninput=render;nav.addEventListener("click",render);
 for(const k of ["language","zone","precision"])$(k).addEventListener("change",()=>{if(!root.hidden)render()});
})();
