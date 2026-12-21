param([string]$Compiler = 'ISCC.exe')
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot)
try {
    & .\cargo-rgb.ps1 build --release --locked
    if ($LASTEXITCODE) { throw 'Release build failed' }
    $metadata = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
    $version = $metadata.packages[0].version
    $icon = Get-ChildItem 'target/release/build/acer-rgb-single-zone*' -Directory |
        Get-ChildItem -Recurse -File -Filter keyprism.ico |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (!$icon) { throw 'KeyPrism icon missing' }
    Copy-Item -LiteralPath $icon.FullName -Destination target/KeyPrism.ico
    & $Compiler /Q "/DVersion=$version" installer/KeyPrism.iss
    if ($LASTEXITCODE) { throw 'Installer compilation failed' }
} finally {
    Pop-Location
}
