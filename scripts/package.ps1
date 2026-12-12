# Package only the release executable, license, public guides and synthetic data.
param([string]$Output='dist')
$ErrorActionPreference='Stop'
$target = ((rustc -vV | Select-String '^host: ').Line -replace '^host: ','').Trim()
if ($target -notmatch '^(x86_64|aarch64)-(unknown-linux-gnu|apple-darwin|pc-windows-msvc|pc-windows-gnu)$') {throw 'Unsupported native toolchain'}
$windowsHost=$target.Contains('windows')
$exe=if($windowsHost){'incidentrail.exe'}else{'incidentrail'}
$binary=Join-Path 'target/release' $exe
$version=(& $binary --version)
if ($LASTEXITCODE -ne 0 -or $version -notmatch '^incidentrail ([0-9]+\.[0-9]+\.[0-9]+)$'){throw 'Run cargo build --release --locked first'}
$version=$Matches[1]
if($env:GITHUB_REF_TYPE -eq 'tag' -and $env:GITHUB_REF_NAME -ne "v$version"){throw 'Tag and executable version differ'}
$name="incidentrail-$version-$target"
$stage=Join-Path $Output $name
if(Test-Path -LiteralPath $stage){throw 'Choose a new package directory'}
$null=New-Item -ItemType Directory -Path $stage
Copy-Item -LiteralPath $binary, 'LICENSE','README.md','README.ja.md','incidentrail.example.toml','CONTRIBUTING.md','BACKLOG.md','PROGRESS.md' -Destination $stage
Copy-Item -LiteralPath docs -Destination $stage -Recurse
$examples=Join-Path $stage 'examples'
$null=New-Item -ItemType Directory -Path $examples
Copy-Item -LiteralPath 'examples/planorama-sample.svg','examples/multiservice','examples/telemetry','examples/platform','examples/changes','examples/scopes' -Destination $examples -Recurse
$artifact=Join-Path $Output $name
if($windowsHost){
 $artifact+='.zip'
 Compress-Archive -LiteralPath $stage -DestinationPath $artifact
}else{
 $artifact+='.tar.gz'
 tar -czf $artifact -C $Output $name
 if($LASTEXITCODE){throw 'Packaging failed'}
}
$sum=(Get-FileHash -Algorithm SHA256 -LiteralPath $artifact).Hash.ToLowerInvariant()
$leaf=Split-Path $artifact -Leaf
Set-Content -Encoding ascii -LiteralPath "$artifact.sha256" -Value "$sum  $leaf"
Write-Output "$sum  $leaf"
