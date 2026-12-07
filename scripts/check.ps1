<#
.SYNOPSIS
    Runs all quality, formatting, lint, test, and architecture checks for Yomu.
#>
param (
    [int]$MaxLines = 500
)

$ErrorActionPreference = "Stop"
$rootDir = (Get-Item $PSScriptRoot).Parent.FullName

# Ensure fxc.exe is available on Windows for GPUI shader compilation
if (-not (Get-Command "fxc.exe" -ErrorAction SilentlyContinue)) {
    $fxc = Get-ChildItem -Path "C:\Program Files (x86)\Windows Kits\10\bin" -Recurse -Filter "fxc.exe" -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match "\\x64\\fxc\.exe$" } |
        Sort-Object FullName -Descending |
        Select-Object -First 1
    if ($fxc) {
        $env:PATH = "$($fxc.DirectoryName);$env:PATH"
    }
}

Push-Location $rootDir
try {
    Write-Host "[1/5] Checking Rust formatting..." -ForegroundColor Cyan
    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { throw "cargo fmt check failed." }

    Write-Host "[2/5] Running Clippy (-D warnings)..." -ForegroundColor Cyan
    cargo clippy --workspace --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw "cargo clippy failed." }

    Write-Host "[3/5] Running workspace tests..." -ForegroundColor Cyan
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed." }

    Write-Host "[4/5] Checking file size limit (max $MaxLines lines per .rs file)..." -ForegroundColor Cyan
    $oversized = @()
    Get-ChildItem -Path (Join-Path $rootDir "crates") -Recurse -Filter "*.rs" | ForEach-Object {
        $lineCount = (Get-Content $_.FullName | Measure-Object -Line).Lines
        if ($lineCount -gt $MaxLines) {
            $oversized += "$($_.FullName) ($lineCount lines)"
        }
    }
    if ($oversized.Count -gt 0) {
        throw "Files exceeding $MaxLines lines:`n - $($oversized -join "`n - ")"
    }

    Write-Host "[5/5] Checking crate boundary rules (no gpui in yomu-core / yomu-shared)..." -ForegroundColor Cyan
    foreach ($crate in @("yomu-core", "yomu-shared")) {
        $manifest = Get-Content (Join-Path $rootDir "crates\$crate\Cargo.toml") -Raw
        if ($manifest -match "(?m)^\s*gpui\b") {
            throw "Architecture violation: $crate must not depend on gpui."
        }
    }

    Write-Host "`nAll checks passed!" -ForegroundColor Green
} finally {
    Pop-Location
}
