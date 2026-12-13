// A print view of the full retained report. Text nodes preserve log text safely.
(() => {
 const paper=el("article");paper.id="paper";document.body.append(paper);
 const clip=s=>String(s??"").slice(0,220);
 function build(){
  paper.replaceChildren();
  const add=(tag,content,cls="")=>{const n=el(tag,cls,content);paper.append(n);return n};
  const table=(headers,rows,cls="")=>{
   const grid=el("table",cls),head=grid.createTHead().insertRow();
   for(const h of headers)head.append(el("th","",h));
   const body=grid.createTBody();
   for(const values of rows){
    const tr=body.insertRow();
    for(const v of values)tr.insertCell().textContent=v==null||v===""?"—":clip(v);
   }
   paper.append(grid);
  };
  const stamp=s=>s?date(Date.parse(s)):"—";
  const path=a=>[a.env,a.account,a.region].filter(Boolean).join(" / ")||"—";
  add("div","incidentrail    /    "+t("障害調査レポート","INCIDENT REVIEW")+"    ·    "+tz,"folio");
  add("h1",clip(report.title));if(report.summary)add("p",clip(report.summary));
  add("small",t("保持された全記録が対象です。画面上の検索・ズームは適用されません。","All retained observations, independent of screen filters and zoom."));
  if(!report.masked)add("p",t("マスク無効・取り扱い注意","Unmasked private data"),"caution");
  if(report.truncated)add("p",t("保持上限のため解析は部分的です。","Partial results due to retention limits."),"caution");
  const kpi=add("div","","figures");
  for(const [title,v] of [[t("保持イベント","Retained events"),num(events.length)],[t("HTTP 失敗 / 観測","HTTP failures / observations"),num(stats.failed)+" / "+num(stats.requests)],[t("観測エラー率","HTTP error rate"),pct(stats.error_rate)]]){
   const cell=el("div","figure",title);cell.append(el("strong","",v));kpi.append(cell)
  }
  add("p",t("解析失敗 ","Rejected records ")+num(report.failed)+" · "+t("時刻不明 ","Unresolved times ")+num(report.unknown));
  add("h2",t("推定時刻と根拠","Incident times and evidence"));
  table([t("区分","Milestone"),t("日時","Time"),t("イベント","Event")],[
    [t("発生","Start"),"start"],[t("検知","Detection"),"detected"],[t("対応開始","Response"),"response_started"],[t("復旧","Recovery"),"end"]
  ].map(([label,key])=>[label,stamp(stats[key]),stats.evidence?.[key]?"#"+stats.evidence[key]:"—"]));
  const areas=stats.diagnosis.areas;
  add("h2",t("影響範囲とリクエスト","Impact and requests"));
  table([t("対象","Scope"),t("異常サービス","Services with errors"),t("失敗 / 要求","Failures / requests"),t("ID 不明","Missing IDs")],areas.slice(0,12).map(a=>[path(a),Object.keys(a.blast.services).join(", "),a.requests.failed+" / "+a.requests.requests,a.requests.unidentified]));
  add("small",t("最大 12 区分。区分内の同じ Request ID を集約し、ID 不明は個別に計上しています。","Up to 12 scopes. Matching request IDs are grouped per scope. Missing IDs are counted separately."));
  const rank=stats.investigation.ranking.slice(0,5);
  if(rank.length){
   add("h2",t("調査候補と反証","Investigation candidates and counterexamples"));
   const role={localized:t("発生源候補","Localized"),small_sample:t("少数標本","Small sample"),impact:t("影響先","Impact"),unresolved:t("未特定","Unresolved")};
   const strength={strong:t("強い","Strong"),moderate:t("中程度","Moderate"),limited:t("限定的","Limited")};
   table([t("対象","Target"),t("判定・信頼度","Role and confidence"),t("異常 / 記録","Errors / records"),t("初出・反証例","First error · counterexamples")],rank.map(r=>{
    const a=r.attribution;
    return [[r.service,r.resource_id,r.format].filter(Boolean).join(" / "),(role[a.role]||a.role)+" · "+(strength[a.confidence]||a.confidence),r.errors+" / "+a.observations,"#"+r.first_error_id+" · "+(a.counterexamples.map(n=>"#"+n).join(", ")||"—")];
   }));
   add("small",t("最大 5 件。候補は原因の確定を意味しません。同じ失敗が複数の行に含まれます。","Up to five candidates. Evidence is observational. Rows can overlap."));
  }
  const ids=new Set([...Object.values(stats.evidence||{}),...rank.flatMap(r=>[r.first_error_id,...r.attribution.counterexamples])]);
  const highlights=events.filter(e=>ids.has(e.id));
  for(const e of events){if(highlights.length>=24)break;if(!ids.has(e.id)&&(isChange(e)||isError(e)||events.length<=24))highlights.push(e)}
  if(!highlights.length)highlights.push(...events.slice(0,5));
  const order=new Map(events.map((e,i)=>[e.id,i]));highlights.sort((a,b)=>order.get(a.id)-order.get(b.id));
  add("h2",t("主な観測と出典","Selected observations and sources"));
  table([t("日時","Time"),t("サービス","Service"),t("記録","Observation"),t("出典","Source")],highlights.map(e=>[exact(e,true),e.service,e.message||e.kind,"#"+e.id+" · "+e.source+" / "+e.line]),"obs");
  add("small",t("抜粋。各欄の先頭 220 文字までを表示しています。元ログと照合してから共有してください。","Excerpt. Fields are limited to 220 characters. Review against the source logs before sharing."));
 }
 $("savePdf").onclick=()=>{build();window.print()};
 window.addEventListener("beforeprint",build);
 window.addEventListener("afterprint",()=>paper.replaceChildren());
 build();
})();
