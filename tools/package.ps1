param(
    [string]$TargetDir = $(if (Test-Path 'D:\') { 'D:\arcticfox-target' } else { '' }),
    [string]$OutRoot = '',
    [switch]$SkipBuild
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path 'Cargo.toml' -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw 'version not found in Cargo.toml' }

if ($TargetDir) { $env:CARGO_TARGET_DIR = $TargetDir } elseif ($env:CARGO_TARGET_DIR) { $TargetDir = $env:CARGO_TARGET_DIR }
$release = if ($TargetDir) { Join-Path $TargetDir 'release' } else { Join-Path $root 'target\release' }

if (-not $SkipBuild) {
    $home_ = $env:USERPROFILE
    $env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$home_=home", "--remap-path-prefix=$root=arcticfox") -join [char]0x1f
    cargo build --release --offline -p af-app -p af-indicators -p af-studies
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
}

if (-not $OutRoot) { $OutRoot = Join-Path $root 'dist' }
$out = Join-Path $OutRoot "Arcticfox-$version"
$zip = "$out-win64.zip"
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
if (Test-Path $zip) { Remove-Item $zip -Force }
New-Item -ItemType Directory -Force "$out\Indicators", "$out\sdk\crates" | Out-Null

foreach ($f in 'arcticfox.exe', 'arcticfox_indicators_64.dll', 'arcticfox_studies_64.dll') {
    $p = Join-Path $release $f
    if (-not (Test-Path $p)) { throw "missing $p" }
    Copy-Item $p $out
}
foreach ($f in 'README.md', 'CHANGELOG.md', 'config.example.toml') { Copy-Item (Join-Path $root $f) $out }
Copy-Item (Join-Path $root 'assets\AlertSounds') "$out\AlertSounds" -Recurse
Copy-Item (Join-Path $root 'sdk\README.md') "$out\sdk"
Copy-Item (Join-Path $root 'sdk\include') "$out\sdk\include" -Recurse
Copy-Item (Join-Path $root 'sdk\templates') "$out\sdk\templates" -Recurse
Copy-Item (Join-Path $root 'crates\af-sdk') "$out\sdk\crates\af-sdk" -Recurse
Copy-Item (Join-Path $root 'crates\af-sdk-sys') "$out\sdk\crates\af-sdk-sys" -Recurse

$sys = @"
[package]
name = "af-sdk-sys"
version = "$version"
edition = "2021"
license = "UNLICENSED"

[workspace]

[dependencies]
"@
$sdk = @"
[package]
name = "af-sdk"
version = "$version"
edition = "2021"
license = "UNLICENSED"

[workspace]

[dependencies]
af-sdk-sys = { path = "../af-sdk-sys" }
"@
$enc = New-Object System.Text.UTF8Encoding($false)
[IO.File]::WriteAllText("$out\sdk\crates\af-sdk-sys\Cargo.toml", $sys, $enc)
[IO.File]::WriteAllText("$out\sdk\crates\af-sdk\Cargo.toml", $sdk, $enc)

$bad = Get-ChildItem $out -Recurse -Force | Where-Object {
    $_.Name -in 'config.toml', 'Rithmic', 'logs', 'arcticfox-settings.json', 'Data', 'target' -or $_.Name -like '*.lock' -or $_.Name -like '*.log'
}
if ($bad) { throw ('private files in the package: ' + (($bad | ForEach-Object FullName) -join ', ')) }
$latin = [Text.Encoding]::GetEncoding(28591)
foreach ($f in Get-ChildItem $out -Recurse -File -Force) {
    $t = $latin.GetString([IO.File]::ReadAllBytes($f.FullName))
    foreach ($w in "Users\$env:USERNAME", "Users/$env:USERNAME", ('PRIVATE KEY' + '-----')) {
        if ($t.IndexOf($w, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "private text in the package: $($f.FullName)" }
    }
}

Compress-Archive -Path $out -DestinationPath $zip -CompressionLevel Optimal
Write-Host "package: $zip"
