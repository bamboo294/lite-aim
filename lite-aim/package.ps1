$ErrorActionPreference = "Stop"

$ProjectDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$WorkspaceDir = Split-Path -Parent $ProjectDir
$Version = "1.0.0"
$PackageName = "lite-aim-v$Version-win64"
$StageDir = Join-Path $WorkspaceDir "dist\$PackageName"
$ZipPath = Join-Path $WorkspaceDir "dist\$PackageName.zip"

Write-Host "=== [1/4] Running unit tests ===" -ForegroundColor Cyan
Push-Location $ProjectDir
try {
    cargo test
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed with exit code $LASTEXITCODE" }

    Write-Host "=== [2/4] Building release binary ===" -ForegroundColor Cyan
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}

$ExeSource = Join-Path $ProjectDir "target\release\lite-aim.exe"
$ReadmeSource = Join-Path $ProjectDir "README.md"
if (-not (Test-Path $ExeSource)) {
    throw "Release executable not found: $ExeSource"
}

Write-Host "=== [3/4] Staging portable package ===" -ForegroundColor Cyan
if (Test-Path $StageDir) {
    Remove-Item -Path $StageDir -Recurse -Force
}
if (Test-Path $ZipPath) {
    Remove-Item -Path $ZipPath -Force
}
New-Item -ItemType Directory -Path $StageDir -Force | Out-Null

Copy-Item -Path $ExeSource -Destination (Join-Path $StageDir "lite-aim.exe") -Force
Copy-Item -Path $ExeSource -Destination (Join-Path $WorkspaceDir "lite-aim.exe") -Force
Copy-Item -Path $ReadmeSource -Destination (Join-Path $StageDir "README.md") -Force

$Hash = (Get-FileHash -Path (Join-Path $StageDir "lite-aim.exe") -Algorithm SHA256).Hash.ToLowerInvariant()
$ReadmeHash = (Get-FileHash -Path (Join-Path $StageDir "README.md") -Algorithm SHA256).Hash.ToLowerInvariant()
@(
    "$Hash  lite-aim.exe"
    "$ReadmeHash  README.md"
) | Set-Content -Path (Join-Path $StageDir "SHA256SUMS.txt") -Encoding ASCII

Write-Host "=== [4/4] Creating zip archive ===" -ForegroundColor Cyan
Compress-Archive -Path "$StageDir\*" -DestinationPath $ZipPath -CompressionLevel Optimal -Force

$ExeItem = Get-Item (Join-Path $StageDir "lite-aim.exe")
$ZipItem = Get-Item $ZipPath
Write-Host ""
Write-Host "PACKAGE READY:" -ForegroundColor Green
Write-Host ("  Folder : {0}" -f $StageDir)
Write-Host ("  ZIP    : {0} ({1:N2} MB / {2} bytes)" -f $ZipItem.FullName, ($ZipItem.Length / 1MB), $ZipItem.Length)
Write-Host ("  EXE    : {0} ({1:N2} MB / {2} bytes)" -f $ExeItem.FullName, ($ExeItem.Length / 1MB), $ExeItem.Length)
Write-Host ("  SHA256 : {0}" -f $Hash)
