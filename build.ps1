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

Get-Process -Name 'MiyoRadial' -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 250

Copy-Item $targetExe $outExe -Force
$item = Get-Item $outExe
$sizeKb = [Math]::Round($item.Length / 1KB, 1)
$vi = $item.VersionInfo
Write-Host "Built $outExe ($sizeKb KB) | $($vi.ProductName) v$($vi.FileVersion)"
