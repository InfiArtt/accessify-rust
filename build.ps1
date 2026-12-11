# Build Accessify (release) and put NVDA's controller client next to it.
#
# The GNU Rust toolchain's own dlltool is in a folder that is not on PATH; this script adds it.
# Pass -NvdaDll with the path of a 64-bit nvdaControllerClient.dll to copy it next to the program.
param(
	[string]$NvdaDll = ""
)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$sysroot = (rustc --print sysroot).Trim()
$env:PATH = "$sysroot\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$env:PATH"
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
if ($NvdaDll -ne "") {
	Copy-Item $NvdaDll "$PSScriptRoot\target\release\nvdaControllerClient.dll" -Force
}
Write-Output "Selesai: $PSScriptRoot\target\release\accessify.exe"
