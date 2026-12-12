# Reproducible Windows benchmark. Existing directories are never overwritten.
param([string]$Exe="target\release\incidentrail.exe",[string]$Output="bench-results",[int]$MaxRows=100000,[int]$Limit=2000)
$ErrorActionPreference='Stop'
$binary=(Resolve-Path -LiteralPath $Exe).Path
$folder=(New-Item -ItemType Directory -Path $Output).FullName
$disk=[IO.DriveInfo]::new([IO.Path]::GetPathRoot($folder))
foreach($n in 1000,10000,100000,1000000,10000000,100000000){
  if($n -gt $MaxRows){break}
  if($disk.AvailableFreeSpace -lt (1GB + 120L*$n)){throw "Low disk space"}
  $path=Join-Path $folder "$n"
  & $binary sample $path --rows $n
  if($LASTEXITCODE -ne 0){throw "sample failed"}
  $source=Join-Path $path 'benchmark.log'
  $dest=Join-Path $path 'report.html'
  $stderr=Join-Path $path 'timings.txt'
  $watch=[Diagnostics.Stopwatch]::StartNew()
  $p=New-Object Diagnostics.Process
  $p.StartInfo.FileName=$binary
  $p.StartInfo.Arguments='analyze "' + $source + '" -o "' + $dest + '" --max-events ' + $Limit + ' --profile'
  $p.StartInfo.UseShellExecute=$false
  $p.StartInfo.CreateNoWindow=$true
  $p.StartInfo.RedirectStandardError=$true
  [void]$p.Start()
  $log=$p.StandardError.ReadToEndAsync()
  $peak=0L
  $cpu=0
  while(!$p.WaitForExit(10)){
     $p.Refresh()
     $peak=[Math]::Max($peak,$p.PeakWorkingSet64)
     if($p.TotalProcessorTime){$cpu=$p.TotalProcessorTime.TotalMilliseconds}
  }
  $watch.Stop()
  $log.Result | Set-Content -Path $stderr
  if($p.ExitCode -ne 0){throw "analysis failed"}
  $result=[pscustomobject]@{rows=$n;wall_ms=$watch.ElapsedMilliseconds;sampled_peak_bytes=$peak;sampled_cpu_ms=$cpu;input_bytes=(Get-Item $source).Length;output_bytes=(Get-Item $dest).Length;profile=((Get-Content $stderr) -join ' ')}
  $result | Export-Csv -NoTypeInformation -Append -Path (Join-Path $folder 'bench.csv')
  $result | Format-List
}
