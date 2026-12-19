$ErrorActionPreference = 'Stop'

$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
$mingwBin = 'C:\Program Files\CodeBlocks\MinGW\bin'
$env:PATH = "$cargoBin;$mingwBin;$env:PATH"

$manifest = Join-Path $PSScriptRoot 'rust\Cargo.toml'
$targetExe = Join-Path $PSScriptRoot 'rust\target\release\miyo-radial.exe'
$outExe = Join-Path $PSScriptRoot 'MiyoRadial.exe'

cargo build --release --manifest-path $manifest
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

Copy-Item $targetExe $outExe -Force
$sizeKb = [Math]::Round((Get-Item $outExe).Length / 1KB, 1)
Write-Host "Built $outExe ($sizeKb KB)"
