$ErrorActionPreference = "Stop"

$csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$fw  = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319"

if (-not (Test-Path $csc)) {
    Write-Error "Không tìm thấy csc.exe tại $csc"
    exit 1
}

$refs = @(
    "$fw\WPF\WindowsBase.dll",
    "$fw\WPF\UIAutomationClient.dll",
    "$fw\WPF\UIAutomationTypes.dll",
    "$fw\System.Windows.Forms.dll",
    "$fw\System.Drawing.dll",
    "$fw\System.IO.Compression.dll",
    "$fw\System.IO.Compression.FileSystem.dll",
    "$fw\System.Web.Extensions.dll",
    "$fw\Microsoft.CSharp.dll"
)

$sources = @(
    "$PSScriptRoot\src\NativeMethods.cs",
    "$PSScriptRoot\src\SoundFx.cs",
    "$PSScriptRoot\src\Config.cs",
    "$PSScriptRoot\src\ExplorerFileResolver.cs",
    "$PSScriptRoot\src\InputHookManager.cs",
    "$PSScriptRoot\src\RadialMenuWindow.cs",
    "$PSScriptRoot\src\FileActions.cs",
    "$PSScriptRoot\src\FnTesterWindow.cs",
    "$PSScriptRoot\src\Program.cs"
)

$outExe = "$PSScriptRoot\MiyoRadial.exe"

$args = @(
    "/nologo",
    "/target:winexe",
    "/platform:x64",
    "/optimize+",
    "/codepage:65001",
    "/out:$outExe"
)

foreach ($r in $refs) {
    $args += "/reference:$r"
}
foreach ($s in $sources) {
    $args += $s
}

Write-Host "Đang biên dịch MiyoRadial.exe (Zero-WPF Ultra-Light)..."
& $csc @args

if ($LASTEXITCODE -ne 0) {
    Write-Error "Biên dịch thất bại (exit code $LASTEXITCODE)"
    exit $LASTEXITCODE
}

Write-Host "Biên dịch thành công: $outExe"
