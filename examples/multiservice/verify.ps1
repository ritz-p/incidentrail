param(
    [Parameter(Mandatory)][string]$Binary,
    [Parameter(Mandatory)][string]$Destination
)
$ErrorActionPreference = 'Stop'
$folder = New-Item -ItemType Directory -Path $Destination
$config = Join-Path $folder.FullName 'bindings.toml'
$result = Join-Path $folder.FullName 'exercise.json'
& $Binary inventory (Join-Path $PSScriptRoot 'inventory.toml') --output $config
if ($LASTEXITCODE -ne 0) { throw 'Inventory failed' }
& $Binary analyze (Join-Path $PSScriptRoot 'events') --config $config --output $result --quiet
if ($LASTEXITCODE -ne 0) { throw 'Analysis failed' }
$raw = Get-Content -LiteralPath $result -Raw -Encoding UTF8
if ($raw -match '123456789012|10\.42\.0\.1[012]|arn:aws:ecs:') { throw 'Private inventory leaked into report' }
$report = $raw | ConvertFrom-Json
if ($report.failed -or $report.unknown -or $report.events.Count -ne 26) { throw 'Unexpected event count' }
$mapped = @($report.events | Where-Object { $_.format -eq 'alb' -and $_.binding_status -eq 'explicit' })
if ($mapped.Count -ne 12) { throw 'Expected 12 mapped ALB requests' }
$tasks = @($report.stats.resource_stats | Where-Object { $_.kind -eq 'ecs_task' })
if ($tasks.Count -ne 3) { throw 'Expected three ECS tasks' }
$traces = @($report.stats.traces | Where-Object { $_.field -eq 'trace_id' -and $_.ids.Count -eq 4 })
if ($traces.Count -ne 6 -or @($traces | Where-Object { $_.errors -eq 4 }).Count -ne 2) { throw 'Unexpected trace groups' }
$canary = @($report.events | Where-Object { $_.service -eq 'payments' -and $_.tags.version -eq '2.0' -and $_.status -eq 503 })
if ($canary.Count -ne 2) { throw 'Missing canary failures' }
Write-Output 'PASS 26 events, 12 ALB bindings, 3 ECS tasks, 6 traces, 2 failed orders'
