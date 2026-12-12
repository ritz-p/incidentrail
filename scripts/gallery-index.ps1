# Generate a linked index for the trusted synthetic gallery.
param([string]$Gallery='gallery')
$ErrorActionPreference='Stop'
$page=@'
<!doctype html><html lang="ja"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'">
<title>incidentrail · 障害調査演習</title>
<style>
*{box-sizing:border-box}body{background:#0c111a;color:#f4f8ff;font:15px/1.6 system-ui,sans-serif;margin:0}main{margin:auto;max-width:1060px;padding:48px 5%}h1{font-size:clamp(24px,4vw,35px);margin:.45em 0}header{color:#59e1c9;font-size:19px;font-weight:700}p,small{color:#a6b6cc}ol{padding:0;border-top:1px solid #374359;margin:28px 0}li{display:grid;grid-template-columns:38px 1fr 105px 102px;align-items:center;border-bottom:1px solid #23314a;padding:.85em .45em;gap:10px}li:hover{background:#141e2d}a{color:#e0eaff;font-weight:600;text-decoration:none}a:hover{text-decoration:underline;color:#56e6cb}li a:last-child{color:#56e6cb;font-size:13px;text-align:right}span{font:14px monospace;color:#93a7c4}b{font:14px monospace;color:#fe9ba4;text-align:right}@media(max-width:640px){li{grid-template-columns:24px 1fr 65px}li a:last-child{grid-column:2;text-align:left}}
</style><main><header>incidentrail &nbsp; / &nbsp; 01–20</header><h1>障害調査演習</h1>
<p>すべて架空のシナリオです。タイトルからタイムラインを開き、赤い帯の前後で何が起きたかを確認してください。右の数値は HTTP 失敗件数と総リクエスト数です。</p><ol>
'@
foreach($n in 1..20){
    $id='{0:D2}' -f $n
    $item=Get-Content -LiteralPath "$Gallery\$id\expected.json" -Raw -Encoding UTF8 | ConvertFrom-Json
    foreach($file in 'report.html','report.md'){
        if(!(Test-Path -LiteralPath "$Gallery\$id\$file")){throw "Missing $id $file"}
    }
    $label=[Net.WebUtility]::HtmlEncode($item.title)
    $page+='<li><span>{0}</span><a href="{0}/report.html">{1}</a><b>{2}/{3}</b><a href="{0}/report.md">Markdown</a></li>' -f $id,$label,$item.failed,$item.requests
}
$page+='</ol><small>各フォルダーの logs に調査資料、expected.json に答えがあります。時刻の近さだけでは原因は特定できません。</small></main></html>'
$dest=Join-Path (Resolve-Path -LiteralPath $Gallery).Path 'index.html'
if(Test-Path -LiteralPath $dest){throw 'Index already exists'}
[IO.File]::WriteAllText($dest,$page,[Text.UTF8Encoding]::new($false))
