param([switch]$Test,[switch]$Smoke,[switch]$StoreTest)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
$baseDir = "$env:LOCALAPPDATA\LiraBuild"
# Rust panic locations can embed absolute Cargo registry paths in both EXEs.
$mapped = @("--remap-path-prefix=$env:USERPROFILE=/user","--remap-path-prefix=$baseDir=/build","--remap-path-prefix=$PSScriptRoot=/lira")
if ($env:CARGO_ENCODED_RUSTFLAGS) {
    $mapped = @($env:CARGO_ENCODED_RUSTFLAGS) + $mapped
} elseif ($env:RUSTFLAGS) {
    $mapped = @($env:RUSTFLAGS -split ' ' | Where-Object { $_ }) + $mapped
}
$env:CARGO_ENCODED_RUSTFLAGS = $mapped -join [char]31
if (Test-Path -LiteralPath "$baseDir\cargo\bin\cargo.exe") {
    $env:RUSTUP_HOME = "$baseDir\rustup"
    $env:CARGO_HOME = "$baseDir\cargo"
    $bin = "$env:RUSTUP_HOME\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained"
    $env:PATH = "$baseDir\mingw64\bin;$bin;$env:CARGO_HOME\bin;$env:PATH"
}
$env:CARGO_BUILD_JOBS = "2"
$env:CARGO_TARGET_DIR = "$baseDir\target"
$binDir = "$env:CARGO_TARGET_DIR\release"
New-Item -ItemType Directory -Force $binDir, .\release | Out-Null
if (-not (Get-Command windres.exe -ErrorAction SilentlyContinue)) {throw 'Install MinGW-w64 binutils and stable Rust x86_64-pc-windows-gnu.'}
function Invoke-LiraCargo {
    & cargo.exe @args
    if ($LASTEXITCODE) {throw 'Cargo failed'}
}
$metadata = Invoke-LiraCargo metadata --locked --format-version 1 | ConvertFrom-Json
$dep = $metadata.packages | Where-Object name -eq 'webview2-com-sys' | Select-Object -First 1
$loader = Join-Path (Split-Path $dep.manifest_path) 'x64\WebView2Loader.dll'
Copy-Item -LiteralPath $loader -Destination $binDir -Force
if ($Test) { Invoke-LiraCargo test --locked --release }
if ($Smoke -or $StoreTest) {
    Invoke-LiraCargo build --locked --release --features smoke
    $flags = @('--smoke')
    if ($StoreTest) { $flags += '--check-store' }
    $proc = Start-Process -FilePath "$binDir\lira.exe" -ArgumentList $flags -WindowStyle Hidden -PassThru
    if (!$proc.WaitForExit(100000) -or $proc.ExitCode -ne 0) {throw 'Smoke process failed'}
    $log = Get-Content -LiteralPath "$baseDir\smoke.log" -Encoding UTF8
    $last = [Array]::LastIndexOf($log,'Session initialized')
    $log[$last..($log.Length-1)] | Set-Content -LiteralPath .\test-report.txt -Encoding UTF8
    Get-Content .\test-report.txt
    if ($log[-1] -notmatch 'DONE') {throw 'Smoke checks failed'}
}
Invoke-LiraCargo build --release --locked
$icon = Get-ChildItem -LiteralPath "$binDir\build" -Filter 'Lira-1.10.5.ico' -File -Recurse | Where-Object { $_.Directory.Parent.Name -match '^lira-[0-9a-f]+$' -or $_.Directory.Parent.Parent.Name -eq 'lira' } | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
if (!$icon) {throw 'Missing shell icon'}
Copy-Item -LiteralPath $icon.FullName -Destination .\release -Force
Copy-Item -LiteralPath "$binDir\lira.exe" -Destination .\release\Lira.exe -Force
Copy-Item -LiteralPath $loader, '.\Инструкция.txt', '.\Licenses.txt' -Destination .\release -Force
if ($Test) { Invoke-LiraCargo test --release --locked --manifest-path .\setup\Cargo.toml }
Invoke-LiraCargo build --release --locked --manifest-path .\setup\Cargo.toml
Copy-Item -LiteralPath "$binDir\lira-setup.exe" -Destination .\Lira-Setup.exe -Force
foreach ($file in '.\release\Lira.exe', '.\Lira-Setup.exe') {
    $bytes = [IO.File]::ReadAllBytes((Resolve-Path $file).Path)
    foreach ($encoding in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode) {
        $raw = $encoding.GetString($bytes)
        if ($raw.IndexOf($env:USERPROFILE,[StringComparison]::OrdinalIgnoreCase) -ge 0) {
            throw "Local profile path remains in $file"
        }
    }
}
Compress-Archive -LiteralPath .\release\Lira.exe,.\release\Lira-1.10.5.ico,.\release\WebView2Loader.dll,.\release\Инструкция.txt,.\release\Licenses.txt -DestinationPath .\Lira-1.10.5.zip -Force
Get-Item .\release\Lira.exe, .\Lira-Setup.exe, .\Lira-1.10.5.zip | Select-Object Name,Length
