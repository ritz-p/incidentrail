# Recreate the entire gallery from scratch. Only logs/ goes into the analyzer.
param([string]$Exe="target\release\incidentrail.exe",[string]$Output="gallery")
$ErrorActionPreference="Stop"
& $Exe sample $Output --scenario all
if($LASTEXITCODE -ne 0){throw 'Choose a new output directory'}
foreach($case in Get-ChildItem -LiteralPath $Output -Directory | Sort-Object Name){
    $folder=$case.FullName
    & $Exe analyze "$folder\logs" --config "$folder\report.toml" --format html,markdown --output "$folder\report" --quiet
    if($LASTEXITCODE -ne 0){throw "Failed to render $folder"}
    $page=[IO.File]::ReadAllText("$folder\report.html")
    $payload=[regex]::Match($page,'<script type="application/json" id="data">([^<]+)</script>').Groups[1].Value
    $report=ConvertFrom-Json -InputObject $payload
    $key=Get-Content -LiteralPath "$folder\expected.json" -Encoding UTF8 -Raw | ConvertFrom-Json
    if($report.unknown -or $report.failed -or $report.truncated -or $report.events.Count -ne $key.timeline.Count){throw "Unexpected row count in $folder"}
    foreach($field in 'requests','failed','success','error_rate'){
        if([Math]::Abs($report.stats.$field-$key.$field) -gt 0.000001){throw "$field mismatch in $folder"}
    }
    for($i=0;$i -lt $key.timeline.Count;$i++){
        $expected=$key.timeline[$i]
        $actual=$report.events[$i]
        if($actual.utc -ne $expected[0] -or $actual.service -ne $expected[1]){throw "Timeline mismatch in $folder at $i"}
        if($actual.service -eq 'ALB' -and $actual.status -ne $expected[2]){throw "Status mismatch in $folder at $i"}
    }
    $reasons=$report.stats.anomalies.reason
    if(!($reasons -contains 'high HTTP error rate (%)') -or !($reasons -contains 'high mean latency (ms)')){throw "Missing expected anomaly in $folder"}
    if($page.Contains($key.cause)){throw 'Answer key present in report'}
    if($key.scenario -eq 1){
        $tasks=@($report.stats.resource_stats | Where-Object kind -eq 'ecs_task' | Sort-Object requests)
        if($tasks.Count -ne 2 -or $tasks[0].requests -ne 79 -or $tasks[0].failed -ne 79 -or $tasks[1].requests -ne 246 -or $tasks[1].failed -ne 0){throw 'Unexpected ECS task split'}
        $trace=$report.stats.traces[0]
        $services=@($report.events | Where-Object { $trace.ids -contains $_.id } | ForEach-Object service)
        if($trace.field -ne 'trace_id' -or $services.Count -ne 2 -or $services -notcontains 'ALB' -or $services -notcontains 'Checkout'){throw 'Missing cross-service trace'}
        $versions=$report.stats.versions
        $rollout=@($versions.deployments | Where-Object { $_.scope.service -eq 'checkout' -and $_.scope.format -eq 'alb' })
        if($versions.groups.Count -ne 2 -or $rollout.Count -ne 3 -or $rollout[1].before.failed -ne 0 -or $rollout[1].after.failed -ne 66){throw 'Unexpected version comparison'}
    }
    Write-Output ("PASS {0}  events={1}  HTTP failures={2}/{3}" -f $case.Name,$report.total,$report.stats.failed,$report.stats.requests)
}
