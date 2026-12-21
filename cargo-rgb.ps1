$CargoArgs = $args
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$originalPath = $env:Path
$originalFlags = $env:RUSTFLAGS
try {
    $env:Path = "$PSScriptRoot\target\w64devkit\bin;$originalPath"
    $env:RUSTFLAGS = '-C link-self-contained=yes'
    cargo @CargoArgs
    exit $LASTEXITCODE
} finally {
    $env:Path = $originalPath
    $env:RUSTFLAGS = $originalFlags
    Pop-Location
}
