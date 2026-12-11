# Build Accessify (release) and put NVDA's controller client next to it.
#
# The GNU Rust toolchain's own dlltool is in a folder that is not on PATH; this script adds it.
# NVDA's controller client (third_party\nvda) is copied next to the program; -NvdaDll names another.
param(
	[string]$NvdaDll = "$PSScriptRoot\third_party\nvda\nvdaControllerClient.dll"
)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$sysroot = (rustc --print sysroot).Trim()
$env:PATH = "$sysroot\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$env:PATH"
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Copy-Item $NvdaDll "$PSScriptRoot\target\release\nvdaControllerClient.dll" -Force
Write-Output "Built: $PSScriptRoot\target\release\accessify.exe"
