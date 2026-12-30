param(
    [string]$BuildDir = 'D:\Arcticfox\target\quick',
    [string]$OutRoot = 'D:\Arcticfox\installer'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value

New-Item -ItemType Directory -Force "$OutRoot\stage\release" | Out-Null
foreach ($f in 'arcticfox.exe', 'arcticfox_indicators_64.dll', 'arcticfox_studies_64.dll') {
    Copy-Item "$BuildDir\$f" "$OutRoot\stage\release" -Force
}
& "$root\tools\package.ps1" -SkipBuild -TargetDir "$OutRoot\stage" -OutRoot $OutRoot
$out = "$OutRoot\Arcticfox-$version"

$crt = Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory |
    Sort-Object FullName | Select-Object -Last 1
if (-not $crt) { throw 'no VC redist folder found' }
foreach ($f in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') { Copy-Item "$($crt.FullName)\$f" $out }
Write-Host "runtime from $($crt.FullName)"

$zip = "$out-win64.zip"
Remove-Item $zip -Force
Add-Type -AssemblyName System.IO.Compression.FileSystem
[IO.Compression.ZipFile]::CreateFromDirectory($out, $zip, 'Optimal', $false)

$gen = "$OutRoot\stage\version.cs"
@"
using System.Reflection;
[assembly: AssemblyTitle("Arcticfox Trading Setup")]
[assembly: AssemblyProduct("Arcticfox Trading")]
[assembly: AssemblyVersion("$version.0")]
[assembly: AssemblyFileVersion("$version.0")]
static class AF_VERSION { public const string Value = "$version"; }
"@ | Set-Content $gen -Encoding UTF8

$setup = "$OutRoot\ArcticfoxTrading-Setup-$version.exe"
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /platform:x64 /optimize+ /debug- `
    "/out:$setup" "/win32manifest:$PSScriptRoot\app.manifest" "/resource:$zip,package.zip" `
    /r:System.dll /r:System.Core.dll /r:System.Drawing.dll /r:System.Windows.Forms.dll /r:Microsoft.CSharp.dll `
    /r:System.IO.Compression.dll /r:System.IO.Compression.FileSystem.dll "$PSScriptRoot\Setup.cs" $gen
if ($LASTEXITCODE -ne 0) { throw 'csc failed' }
Write-Host "setup: $setup"
