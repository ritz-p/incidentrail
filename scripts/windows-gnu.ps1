# Dot-source for this PowerShell session only, from the repository root.
param([string]$ToolBin=(Join-Path $PSScriptRoot '..\.local\llvm'))
if (!(Test-Path -LiteralPath (Join-Path $ToolBin 'dlltool.exe'))){throw 'Pass -ToolBin with the x64 llvm-mingw bin directory.'}
$env:RUSTUP_TOOLCHAIN="1.98.1-x86_64-pc-windows-gnu"
$env:Path=(Resolve-Path -LiteralPath $ToolBin).Path+';'+$env:Path
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$(rustc --print sysroot)\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained\x86_64-w64-mingw32-gcc.exe"
if (!(Test-Path -LiteralPath $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER)){throw 'Install the pinned GNU toolchain via rustup first.'}
