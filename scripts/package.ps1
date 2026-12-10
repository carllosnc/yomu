<#
.SYNOPSIS
    Packages Yomu into a standalone redistributable zip archive for Windows.
.PARAMETER OutDir
    Output directory for the packaged release (defaults to 'dist').
#>
param (
    [string]$OutDir = "dist"
)

$ErrorActionPreference = "Stop"
$rootDir = (Get-Item $PSScriptRoot).Parent.FullName

# 1. Extract version from Cargo.toml
$cargoToml = Get-Content (Join-Path $rootDir "Cargo.toml") -Raw
if ($cargoToml -match 'version\s*=\s*"([^"]+)"') {
    $version = $matches[1]
} else {
    $version = "0.1.0"
}

# 2. Ensure fxc.exe is on PATH for GPUI shader compilation
if (-not (Get-Command "fxc.exe" -ErrorAction SilentlyContinue)) {
    $fxc = Get-ChildItem -Path "C:\Program Files (x86)\Windows Kits\10\bin" -Recurse -Filter "fxc.exe" -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match "\\x64\\fxc\.exe$" } |
        Sort-Object FullName -Descending |
        Select-Object -First 1
    if ($fxc) {
        $env:PATH = "$($fxc.DirectoryName);$env:PATH"
        Write-Host "Windows SDK fxc.exe added to PATH: $($fxc.DirectoryName)"
    }
}

# 3. Build release binary
Write-Host "Building Yomu v$version (yomu-app) in Release mode (LTO + opt-level=3 + strip)..."
Push-Location $rootDir
try {
    cargo build --release -p yomu-app
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to build yomu-app in release mode."
    }
} finally {
    Pop-Location
}

$releaseExe = Join-Path $rootDir "target\release\yomu.exe"
if (-not (Test-Path $releaseExe)) {
    throw "Executable not found at $releaseExe"
}

# 4. Prepare staging folder
$distRoot = Join-Path $rootDir $OutDir
$bundleName = "yomu-v$version-windows-x86_64"
$stageDir = Join-Path $distRoot $bundleName

if (Test-Path $stageDir) {
    Remove-Item $stageDir -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null

Write-Host "Copying files to $stageDir..."
Copy-Item $releaseExe -Destination (Join-Path $stageDir "yomu.exe")
Copy-Item (Join-Path $rootDir "README.md") -Destination $stageDir
Copy-Item (Join-Path $rootDir "LICENSE") -Destination $stageDir

# 5. Create ZIP archive
$zipPath = Join-Path $distRoot "$bundleName.zip"
if (Test-Path $zipPath) {
    Remove-Item $zipPath -Force
}

Write-Host "Compressing to $zipPath..."
Compress-Archive -Path "$stageDir\*" -DestinationPath $zipPath -CompressionLevel Optimal

# 6. Generate SHA256 checksum
$hash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash.ToLower()
$hashFile = "$zipPath.sha256"
"$hash  $bundleName.zip" | Out-File -FilePath $hashFile -Encoding utf8

$zipItem = Get-Item $zipPath
$zipMb = [math]::Round($zipItem.Length / 1MB, 2)
$exeItem = Get-Item (Join-Path $stageDir "yomu.exe")
$exeMb = [math]::Round($exeItem.Length / 1MB, 2)

Write-Host "=================================================" -ForegroundColor Green
Write-Host "Yomu v$version package created successfully!" -ForegroundColor Green
Write-Host " - Executable : $exeMb MB"
Write-Host " - ZIP Archive: $zipPath ($zipMb MB)"
Write-Host " - SHA256     : $hash"
Write-Host "=================================================" -ForegroundColor Green
