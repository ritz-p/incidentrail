# Windows smoke test for trusted, synthetic incidentrail reports only.
# Runs local file:// in two isolated Edge sessions. No WebDriver or server.
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)] [string] $Report,
    [string] $Screenshot,
    [string] $WorkDir = (Join-Path $PWD 'work\browser'),
    [string] $Edge = (Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft\Edge\Application\msedge.exe'),
    [ValidateRange(320,4096)] [int] $Width = 1440,
    [ValidateRange(500,4096)] [int] $Height = 1080
)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path -LiteralPath $Edge -PathType Leaf)) { throw 'Edge not found. Pass -Edge with its executable path.' }
$source = (Resolve-Path -LiteralPath $Report).ProviderPath
$utf8 = New-Object System.Text.UTF8Encoding($false)
$html = [IO.File]::ReadAllText($source, $utf8)
if (-not $html.Contains('id="timeline"') -or -not $html.Contains('id="data"') -or -not $html.Contains('</body>')) {
    throw 'Expected an incidentrail report.'
}
$session = Join-Path ($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($WorkDir)) ('edge-' + [guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($session)
$testPage = Join-Path $session 'verify.html'
$probe = @'
<script>
(() => {
 const out=document.createElement('pre');out.id='browser-result';
 try {
  const result={initial_layout_ms:0};
  const check=(test,message)=>{if(!test)throw Error(message)};
  const id=k=>document.getElementById(k);
  const time=(key,f)=>{const a=performance.now();f();void document.body.offsetHeight;result[key]=+(performance.now()-a).toFixed(2)};
  const change=(key,v)=>{id(key).value=v;id(key).dispatchEvent(new Event('change'))};
  void document.body.offsetHeight;
  result.initial_layout_ms=+performance.now().toFixed(2);
  check(id('kpis').children.length===6,'Summary not initialized');
  check(document.querySelector('#rows button.event'),'Use a nonempty synthetic report');
  check(id('timeline').width>0&&id('metric').width>0,'No charts');
  check(document.documentElement.scrollWidth<=innerWidth+1,'Page overflows');
  result.rows=events.length;
  const rangeBefore=end-start;
  time('zoom_ms',()=>id('zoomIn').click());
  check(end-start<rangeBefore,'Zoom did not change viewport');
  const initialStart=start;
  const canvas=id('timeline'),rect=canvas.getBoundingClientRect();
  const x0=rect.left+rect.width*.6,y0=rect.top+12;
  time('wheel_ms',()=>canvas.dispatchEvent(new WheelEvent('wheel',{clientX:x0,clientY:y0,deltaY:-120,cancelable:true})));
  check(start>initialStart,'Wheel zoom failed');
  id('fit').click();check(end-start===rangeBefore,'Could not restore range');
  time('filter_ms',()=>id('errors').click());
  check(visible.length===events.filter(isError).length,'Error filter mismatch');
  id('reset').click();
  if(id('service').options.length>1){
   const name=id('service').options[1].value;
   change('service',name);check(visible.length&&visible.every(e=>e.service===name),'Service mismatch');
   id('reset').click();
  }
  check(visible.length===events.length,'Reset failed');
  const query=text=>{id('search').value=text;filter()};
  query('@http.status_code:>=500 -@duration:>500');
  check(visible.length===events.filter(e=>e.status>=500&&!(e.latency_ms>500)).length,'Numeric query mismatch');
  const toy={tags:{env:'prod',service:'checkout api',version:'a'},resources:[{kind:'alb',id:'front'}],status:503};
  check(compileSearch('env:prod service:"checkout api" resource:front status:error')(toy),'Combined query failed');
  if(resourceKinds.has('alb'))check(compileSearch('alb:front')(toy),'Typed resource query failed');
  check(!compileSearch('-version:a')(toy)&&!compileSearch('@duration:<=1')(toy),'Negation or missing value failed');
  query('@duration:>broken');
  check(!visible.length&&id('queryError').textContent,'Malformed numeric query ignored');
  id('reset').click();id('facets').click();
  const facet=document.querySelector('#facetGrid .choices label');
  if(facet){
   const key=facet.parentNode.parentNode.dataset.key,v=facet.title;
   const expected=events.filter(e=>attribute(e,key).includes(v));
   check(facet.lastChild.textContent===num(expected.length),'Facet count mismatch');
   facet.querySelector('input').click();
   check(visible.length===expected.length&&visible.every((e,i)=>e===expected[i]),'Facet filtering failed');
   id('activeFacets').firstChild.click();
   check(visible.length===events.length,'Could not remove facet');
  }
  check(document.documentElement.scrollWidth<=innerWidth+1,'Facets overflow');
  id('facets').click();
  change('laneMode','resource');
  const expectedKeys=new Set();
  for(const e of allTimed){
   if(!e.resources?.length)expectedKeys.add('');
   for(const r of e.resources||[])expectedKeys.add(r.key);
  }
  check(services.length===expectedKeys.size&&services.every(key=>expectedKeys.has(key)),'Incorrect resource lanes');
  check(visible.length===events.length,'Lane switch duplicated events');
  check(buckets.reduce((sum,b)=>sum+b.events,0)===allTimed.length,'Metrics double-counted events');
  document.querySelector('[data-tab="resources"]').click();
  check(!id('resources').hidden&&document.documentElement.scrollWidth<=innerWidth+1,'Resources page overflow');
  if(stats.resource_stats?.length){
   change('resourceSort','requests');
   check(resourceResults.every((r,i)=>!i||resourceResults[i-1].requests>=r.requests),'Resource sorting failed');
   const row=resourceResults[0];
   change('resourceType',row.kind);
   check(resourceResults.length>0&&resourceResults.every(r=>r.kind===row.kind),'Resource type filtering failed');
   document.querySelector('#resourceRows button.resourceLink').click();
   const count=events.filter(e=>e.resources?.some(r=>r.key===row.key)).length;
   check(count&&visible.length===count&&!id('overview').hidden,'Resource drilldown failed');
   id('reset').click();
   check(visible.length===events.length,'Resource filter stayed active');
  }
  document.querySelector('[data-tab="overview"]').click();
  change('laneMode','service');
  time('detail_ms',()=>document.querySelector('#rows button.event').click());
  check(id('detail').open&&id('raw').textContent===events[0].raw,'Detail mismatch');
  id('annotation').value='synthetic note';
  id('annotation').dispatchEvent(new Event('input'));
  check(notes.get(events[0].id)==='synthetic note','Note update failed');
  id('close').click();
  change('language','en');check(document.documentElement.lang==='en','Language mismatch');
  change('zone','UTC');check(tz==='UTC','Time zone mismatch');
  id('theme').click();check(document.documentElement.classList.contains('day'),'Theme mismatch');
  for(const key of ['latency','failed','rate','status'])change('metricType',key);
  for(const key of ['analysis','diagnostics','overview']){
   document.querySelector('[data-tab="'+key+'"]').click();check(!id(key).hidden,'Missing tab');
  }
  document.querySelector('[data-tab="traces"]').click();
  check(!id('traces').hidden,'Missing traces');
  if(stats.traces.length){
   const group=stats.traces[0];
   change('traceType',group.field);
   id('traceSearch').value=group.id;id('traceSearch').dispatchEvent(new Event('input'));
   document.querySelector('#traces .trace-entry').click();
   const firstLink=document.querySelector('#traces .trace-path button');
   check(firstLink.textContent==='#'+group.ids[0],'Bad trace membership');
   firstLink.click();
   check(id('detail').open && active.id===group.ids[0],'Trace evidence missing');
   id('close').click();
  }
  document.querySelector('[data-tab="overview"]').click();
  document.querySelector('[data-tab="versions"]').click();
  check(!id('versions').hidden,'Missing version comparisons');
  if(stats.versions.groups.length){
   check(document.querySelector('#versions .version-row'),'Missing version statistics');
   document.querySelector('#versions .version-row button').click();
   check(id('detail').open && active.id===stats.versions.groups[0].metrics.evidence[0],'Version evidence mismatch');
   id('close').click();
  }
  if(stats.versions.deployments.length){
   const deployment=document.querySelector('#versions article');
   check(deployment.querySelectorAll('.version-row').length===2,'Missing deployment windows');
   deployment.querySelector('button').click();
   check(id('detail').open && active.id===stats.versions.deployments[0].id,'Deployment evidence mismatch');
   id('close').click();
  }
  document.querySelector('[data-tab="overview"]').click();
  {
   document.querySelector('[data-tab="topology"]').click();
   const shape='<svg xmlns="http://www.w3.org/2000/svg"><metadata id="architecture-relationships">[{"from":"a","to":"b"}]</metadata><g data-architecture-id="a" data-terraform-address="aws_lb.hidden" onclick="throw 1"><rect x="40" y="0"/></g><g data-architecture-id="b" data-terraform-address="aws_ecs_service.hidden"><rect x="500" y="0"/></g></svg>';
   topology.load(shape);
   check(!id('topology').hidden&&id('topoNode').options.length===2,'Planorama node count');
   check(id('topoMap').querySelectorAll('line').length===1&&!id('topoMap').querySelector('[onclick]'),'Unsafe diagram markup or missing edge');
   check(document.documentElement.scrollWidth<=innerWidth+1,'Diagram overflow');
   let rejected=false;
   try{topology.parse(shape.replace('data-architecture-id="b"','data-architecture-id="a"'))}catch{rejected=true}
   check(rejected,'Ambiguous architecture IDs accepted');
   const r=allTimed.find(e=>e.resources?.length)?.resources[0];
   if(r){
    const rows=allTimed.filter(e=>e.resources?.some(x=>x.key===r.key));
    change('topoResource',r.key);
    const exportData=topology.aggregate();
    check(exportData.buckets[0].total===rows.length&&!JSON.stringify(exportData).includes('aws_lb.hidden'),'Overlay includes wrong counts or diagram label');
    check(exportData.buckets[0].failed===rows.filter(e=>e.status>=400&&e.status<=599).length,'Overlay failures');
    change('topoWindow','60000');
    check(topology.aggregate().buckets[0].total===rows.filter(e=>e.ms>last-60000&&e.ms<=last).length,'Overlay minute boundary');
    change('topoWindow','0');
    change('topoTime','');
    check(id('topoError').textContent&&topology.aggregate().buckets[0].total===rows.length,'Invalid time handling');
    id('topoEvidence').querySelector('button').click();
    check(id('detail').open,'No linked evidence');id('close').click();
    if(first<last){
     id('topoPlay').click();id('topoPlay').click();
     check(topology.aggregate().buckets[0].total===rows.filter(e=>e.ms===first).length,'Playback restart');
    }
    id('topoRelated').querySelector('button').click();
    check(id('topoNode').value==='1','Missing static relationship');
    change('topoResource',r.key);
    check(id('topoError').textContent&&topology.aggregate().resources.length===1,'Ambiguous binding');
    change('topoNode','0');id('topoDrill').click();
    check(!id('overview').hidden&&visible.length&&visible.every(e=>e.resources.some(x=>x.key===r.key)),'Resource drill-down');
    id('reset').click();
   }
   id('topoClear').click();
   check(id('topoBody').hidden&&!id('topoMap').children.length,'Diagram not cleared');
   document.querySelector('[data-tab="overview"]').click();
  }
    {
   const sample={service:'shop',format:'prometheus',kind:'metric',ms:100000,tags:{env:'test'},metadata:{metric:'cpu',value:0,unit:'%',labels:{host:'alpha',tier:'web'}}};
   const point={...sample,ms:120000,metadata:{...sample.metadata,value:12,labels:{tier:'web',host:'alpha'}}};
   const series=telemetry.collect([sample,point,{...sample,region:'east'},{...sample,metadata:{...sample.metadata,unit:'s'}},{...sample,ms:null}]);
   check(series.length===3&&series[0].points.length===2,'Metric labels, unit, scope or zero lost');
   const log={...sample,kind:'log',ms:40000},span={...log,kind:'span',ms:160000};
   check(telemetry.neighbors([sample,span,log,{...log,ms:39999},{...span,tags:{env:'dev'}}],sample).map(x=>x.kind).join()==='log,span','Metric context escaped scope or time window');
   document.querySelector('[data-tab="telemetry"]').click();
   check(!id('telemetry').hidden&&document.documentElement.scrollWidth<=innerWidth+1,'Metric tab overflow');
   if(id('metricSeries').options.length){
    check(id('metricPlot').width>0,'Metric plot missing');
    const point=telemetry.collect(events)[0].points[0];
    id('metricWindow').click();
    check(!id('overview').hidden&&visible.includes(point)&&end-start<=120000,'Metric window navigation failed');
    id('fit').click();
   }
   document.querySelector('[data-tab="overview"]').click();
  }
  document.querySelector('[data-tab="investigation"]').click();
  check(!id('investigation').hidden,'Missing investigation tab');
  for(const section of ['dependencies','episodes','comparisons','patterns','ranking']){
   document.querySelector('[data-investigation="'+section+'"]').click();
   const selected=document.querySelector('#investigation [aria-pressed="true"]');
   check(selected.dataset.investigation===section,'Investigation selection mismatch');
   const data=stats.investigation[section];
   const first=document.querySelector('#investigation article');
   check(Boolean(first)===Boolean(data.length),'Investigation result mismatch for '+section);
   if(first){
    const link=first.querySelector('.inv-evidence button');
    if(link){
     const eventId=Number(link.textContent.slice(1));
     link.click();
     check(id('detail').open && active.id===eventId,'Investigation evidence mismatch');
     id('close').click();
    }
   }
  }
  if(stats.investigation.ranking.length){
   const first=document.querySelector('#investigation article .inv-evidence button');
   check(first.textContent==='#'+stats.investigation.ranking[0].first_error_id,'Wrong ranking evidence');
  }
  document.querySelector('[data-tab="overview"]').click();
    {
   const open=key=>document.querySelector('[data-tab="'+key+'"]').click();
   const hostile='<img src=x onerror="throw 1">';
   open('overview');id('reset').click();id('fit').click();
   id('search').value='status:error';filter();
   const anchor=events.find(isError)||events[0];
   details(anchor);id('contextLogs').open=true;workspace.setContext();
   change('contextScope','file');
   const context=()=>[...id('contextResults').children].map(b=>Number(b.textContent.split(' ')[0].slice(1)));
   const sameFile=events.filter(e=>e.source===anchor.source).sort((a,b)=>a.line-b.line||a.id-b.id);
   const pos=sameFile.indexOf(anchor);
   check(context().join()===sameFile.slice(Math.max(0,pos-3),pos+4).map(e=>e.id).join(),'Incorrect source context');
   if(Number.isFinite(anchor.ms)){
    change('contextScope','time');
    const at=allTimed.indexOf(anchor);
    check(context().join()===allTimed.slice(Math.max(0,at-3),at+4).map(e=>e.id).join(),'Incorrect chronological context');
   }
   id('pinEvent').click();id('close').click();
   id('zoomIn').click();const windowStart=start;
   const choice=attribute(anchor,'kind')[0];if(choice)toggleFacet('kind',choice);
   open('workspace');
   check(!id('workspace').hidden&&document.documentElement.scrollWidth<=innerWidth+1,'Workspace overflow');
   id('searchName').value=hostile;id('saveSearch').click();
   id('findings').value=hostile;id('hypotheses').value='Check replica count';
   const session=JSON.parse(JSON.stringify(workspace.snapshot('test')));
   check(session.searches.length===1&&session.pins[0]===anchor.id,'Search or pin not saved');
   check(!id('workspace').querySelector('img'),'Unsafe search markup');
   open('overview');id('reset').click();id('fit').click();
   open('workspace');document.querySelector('#workspace .ws-item button').click();
   check(!id('overview').hidden&&id('search').value==='status:error'&&start===windowStart&&(!choice||facetFilters.get('kind')?.has(choice)),'Search restore failed');
   notes.clear();id('findings').value='unchanged';
   for(const bad of [{...session,hash:'other'},{...session,current:{...session.current,query:'"broken'}},{...session,notes:[[anchor.id,9]]}]){
    let rejected=false;
    try{workspace.restore(bad,'test',()=>true)}catch{rejected=true}
    check(rejected&&id('findings').value==='unchanged'&&!notes.size,'Invalid session accepted');
   }
   workspace.restore(session,'test',()=>false);
   check(!notes.size,'Cancelled session overwrote notes');
   workspace.restore(session,'test',()=>true);
   check(notes.get(events[0].id)==='synthetic note'&&id('findings').value===hostile&&id('hypotheses').value==='Check replica count','Session restore failed');
   open('workspace');
   const plan=resources=>JSON.stringify({planned_values:{root_module:{resources}}});
   const a={address:'aws_lb.test',port:80},b={address:'aws_lb.secondary',port:80};
   workspace.previewDiff(plan([a,b]),plan([b,{...a,port:443}]));
   const changes=id('configChanges');
   check(changes.children.length===1&&changes.textContent.includes(a.address)&&!changes.textContent.includes('443'),'Resource order or hidden values incorrect');
   workspace.previewDiff('{"old":1}',JSON.stringify({[hostile]:'CONFIG_ONLY_TEST'}));
   id('revealConfig').click();
   check(changes.children.length===2&&changes.textContent.includes('CONFIG_ONLY_TEST')&&!changes.querySelector('img'),'Unsafe diff or missing changes');
   check(!JSON.stringify(workspace.snapshot('test')).includes('CONFIG_ONLY_TEST'),'Configuration leaked into saved session');
   id('clearConfig').click();check(!changes.children.length,'Config not cleared');
   open('overview');id('reset').click();id('fit').click();
  }
  if(id("changes")){
    document.querySelector('[data-tab="changes"]').click();
    check(document.querySelector("#changes article"),"Missing change records");
    id("changeQuery").value="missing-change-473129";
    id("changeQuery").dispatchEvent(new Event("input"));
    check(!document.querySelector("#changes article"),"Change filtering failed");
    document.querySelector('[data-tab="overview"]').click();
  }
  if(id('scopes')){
   document.querySelector('[data-tab="scopes"]').click();
   check(id('scopeSelect').options.length===stats.scopes.groups.length+1,'Scope count mismatch');
   change('scopeSelect','0');
   check(id('scopes').querySelectorAll('article').length===1,'Scope selection failed');
   document.querySelector('[data-tab="overview"]').click();
  }
  document.querySelector('[data-tab="diagnosis"]').click();
  check(!id('diagnosis').hidden,'Missing diagnosis');
  for(const section of ['origins','blast','requests','signals','incidents','gaps','offsets','coverage']){
   document.querySelector('[data-diagnosis="'+section+'"]').click();
   const selected=document.querySelector('#diagnosis [aria-pressed="true"]');
   check(selected.dataset.diagnosis===section,'Diagnosis selection mismatch');
   const s=stats.diagnosis.areas[0];
   if(!s)continue;
   const counts={requests:s.requests.requests,coverage:7,incidents:s.incidents.items.length,
    gaps:s.gaps.length,offsets:s.offsets.length,signals:s.signals.length};
   if(counts[section])check(document.querySelector('#diagnosis article'),'Missing '+section);
   const link=document.querySelector('#diagnosis .dx-links button');
   if(link){
    const eventId=Number(link.textContent.slice(1));
    link.click();
    check(id('detail').open&&active.id===eventId,'Diagnosis evidence mismatch');
    id('close').click();
   }
  }
  if(stats.diagnosis.areas.length>1){
   change('diagnosisScope','1');
   check(id('diagnosisScope').value==='1','Diagnosis scope switch');
   change('diagnosisScope','0');
  }
  document.querySelector('[data-tab="overview"]').click();
    {
   const tab=k=>document.querySelector('[data-tab="'+k+'"]').click();
   tab("flows");
   check(!id("flows").hidden&&document.documentElement.scrollWidth<=innerWidth+1,"Flow map overflow");
   const edge={env:"prod",account:"1",region:"b",from:"api",to:"db"};
   const toy=flows.routesFor([edge,{...edge,basis:"parent_span"},{...edge,account:"2"}],JSON.stringify(["prod","1","b"]),"api");
   check(toy.length===1&&toy[0].rows.length===2,"Route evidence or partition lost");
   const firstEdge=stats.investigation?.dependencies[0];
   if(firstEdge){
    check(document.querySelector("#flows .flow-map path"),"Missing service map");
    document.querySelector("#flows .service-node").click();
    check(id("flowService").value===firstEdge.from,"Service focus failed");
    document.querySelector("#flows .route-data button").click();
    check(id("detail").open&&active.id===firstEdge.evidence[0],"Missing route evidence");
    id("close").click();
   }
   id("flow-fall").click();
   if(stats.traces.length){
    const group=stats.traces[0],tree=flows.tree(group);
    check(tree.order.length===group.ids.length&&tree.order.every(r=>r.start==null||r.start-tree.left<=tree.width),"Waterfall boundaries");
    document.querySelector("#flows button.span-row").click();
    check(id("detail").open&&active.id===tree.order[0].e.id,"Missing waterfall evidence");
    id("close").click();
   }
   check(document.documentElement.scrollWidth<=innerWidth+1,"Waterfall overflow");
   id("flow-play").click();change("flowPeriod","all");
   if(allTimed.length){
    const slider=id("flowCursor");
    slider.value=slider.max;slider.dispatchEvent(new Event("input"));
    document.querySelector("#flows .current button").click();
    check(id("detail").open&&active.id===allTimed.at(-1).id,"Replay cursor");
    id("close").click();
    if(allTimed.length>1){
     id("flowPlay").click();id("flowPlay").click();id("flowNext").click();
     check(slider.value==="1","Replay restart and step");
    }
   }
   check(document.documentElement.scrollWidth<=innerWidth+1,"Replay overflow");
   tab("overview");
  }
    {
   const tab=k=>document.querySelector('[data-tab="'+k+'"]').click();
   tab("boards");
   const plots=()=>[...document.querySelectorAll("#boards .board-canvas")];
   check(plots().length===3&&plots().every(c=>c.clientWidth&&c.width>0),"Dashboard chart missing");
   const samples=[{ms:0,latency_ms:0,status:200},{ms:5,latency_ms:10,status:500},{ms:9,latency_ms:1000,status:503},{ms:10,latency_ms:20,status:404},{ms:null,latency_ms:2}];
   const heat=boards.collect("heat",samples,0,10,2);
   check(heat.count===3&&heat.bins[0].heat[0]===1&&heat.bins[1].heat[1]===1&&heat.bins[1].heat[6]===1,"Latency bin boundaries");
   check(boards.collect("rate",samples,0,10,2).bins[1].value===100&&boards.collect("p95",samples,0,10,2).total===1000,"Metric aggregation");
   const initial=boards.snapshot();
   id("boardPair").click();id("boardSeconds").value="60";id("boardDates").click();
   check(plots().length===6&&boards.window()[1]===60000,"Paired window layout");
   const wheel=plots()[2],rect=wheel.getBoundingClientRect();
   wheel.dispatchEvent(new WheelEvent("wheel",{clientX:rect.left+rect.width/2,clientY:rect.top+22,deltaY:-20,cancelable:true}));
   check(boards.window()[1]-boards.window()[0]===30000&&plots().every(x=>x!==wheel),"Synchronized zoom failed");
   const zoomed=boards.snapshot();
   boards.restore(initial);boards.restore(zoomed);
   check(boards.window()[1]-boards.window()[0]===30000,"Saved zoom lost");
   id("boardFit").click();check(boards.window()[1]===60000,"Dashboard fit");
   check(document.documentElement.scrollWidth<=innerWidth+1,"Dashboard overflows");
   id("boardEdit").click();id("boardAdd").click();
   const hostile="<img src=x onerror=alert(1)>";
   id("boardTitle").value=hostile;id("boardTitle").dispatchEvent(new Event("input"));
   id("boardQuery3").value="status:error";id("boardQuery3").dispatchEvent(new Event("input"));
   id("boardApply").click();
   const layout=JSON.parse(JSON.stringify(boards.snapshot()));
   check(plots().length===8&&layout.widgets[3].query==="status:error","Widget add or query failed");
   boards.restore(initial);boards.restore(layout);
   check(!id("boards").querySelector("img")&&id("boards").textContent.includes(hostile),"Untrusted title rendered as markup");
   for(const bad of [{...layout,schema:"future"},{...layout,viewport:[2,1]},{...layout,period:{...layout.period,length:0}},{...layout,widgets:[{type:"raw",title:"",query:""}]}]){
    let rejected=false;
    try{boards.restore(bad)}catch{rejected=true}
    check(rejected&&plots().length===8,"Invalid dashboard accepted");
   }
   boards.restore({...initial,widgets:[{type:"events",query:"",title:""}]});
   if(allTimed.length){
    plots()[0].dispatchEvent(new KeyboardEvent("keydown",{key:"Enter"}));
    document.querySelector("#boards .board-links button.mono").click();
    check(id("detail").open&&active.id===allTimed[0].id,"Board evidence mismatch");
    id("close").click();
   }
   boards.restore(initial);tab("overview");
  }
  for(const [locale,caption] of [['ja','\u969c\u5bb3\u8abf\u67fb'],['en','INCIDENT REVIEW']]){
   change('language',locale);window.dispatchEvent(new Event('beforeprint'));
   check(id('paper').textContent.includes(caption)&&id('paper').querySelector('.obs td'),'Missing print summary');
   window.dispatchEvent(new Event('afterprint'));
   check(!id('paper').children.length,'Print view not cleared');
  }
  out.textContent='PASS '+JSON.stringify(result);
 }catch(err){out.textContent='FAIL '+err.message}
 document.body.replaceChildren(out);
})();
</script>
'@
[IO.File]::WriteAllText($testPage, $html.Replace('</body>', $probe + '</body>'), $utf8)
function Invoke-IncidentrailEdge {
    param([string] $Mode, [string] $Path, [string] $Flag)
    $profile = Join-Path $session $Mode
    $stdout = Join-Path $session ($Mode + '.out')
    $stderr = Join-Path $session ($Mode + '.err')
    $url = [Uri]::new($Path).AbsoluteUri
    $browserArgs = @('--headless=new','--no-first-run','--no-default-browser-check','--disable-extensions',
        '--disable-sync','--disable-background-networking','--disable-component-update','--disable-gpu',
        '--force-device-scale-factor=1', "--window-size=$Width,$Height",
        ('--user-data-dir="' + $profile + '"'), $Flag, ('"' + $url + '"'))
    $proc = Start-Process -FilePath $Edge -ArgumentList $browserArgs -WindowStyle Hidden -PassThru -Wait -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    if ($proc.ExitCode -ne 0) { throw "Edge failed. Check $stderr" }
    return $stdout
}
$dump = Invoke-IncidentrailEdge 'verify' $testPage '--dump-dom'
$dom = [IO.File]::ReadAllText($dump, $utf8)
if ($dom -notmatch '<pre id="browser-result">PASS (\{[^<]*\})</pre>') {
    if ($dom -match '<pre id="browser-result">FAIL ([^<]*)</pre>') { throw $Matches[1] }
    throw "Browser test failed. Inspect $dump"
}
$result = $Matches[1]
if ($Screenshot) {
    $png = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Screenshot)
    if ([IO.Path]::GetExtension($png) -ne '.png' -or $png -eq $source) { throw 'Choose a .png output.' }
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($png))
    $capture = Join-Path $session 'capture.png'
    [void](Invoke-IncidentrailEdge 'capture' $source ('--screenshot="' + $capture + '"'))
    if (-not (Test-Path -LiteralPath $capture) -or (Get-Item -LiteralPath $capture).Length -lt 1024) { throw 'No screenshot generated.' }
    Copy-Item -LiteralPath $capture -Destination $png -Force
    Write-Output "Screenshot $png"
}
Write-Output "PASS $result"
Write-Output "Isolated test files $session"
