$ErrorActionPreference = "Stop"

$Repo = "y-wenbin/CodeGraph"
$BinName = "codegraph.exe"
$InstallDir = if ($env:CODEGRAPH_INSTALL_DIR) { $env:CODEGRAPH_INSTALL_DIR } else { Join-Path $HOME ".local\bin" }
$Version = if ($env:CODEGRAPH_VERSION) { $env:CODEGRAPH_VERSION } else { "latest" }

$OsArch = $null
try {
  $OsArch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
} catch {
  $OsArch = $null
}
if (-not $OsArch) {
  $ProcArch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
  $OsArch = "$ProcArch".ToLowerInvariant()
}

switch -Regex ($OsArch) {
  "^(arm64|aarch64)$" { $Target = "aarch64-pc-windows-msvc" }
  "^(x64|amd64|x86_64)$" { $Target = "x86_64-pc-windows-msvc" }
  default {
    throw "Unsupported Windows architecture: $OsArch (expected x64 or arm64)"
  }
}

$Asset = "codegraph-$Target.zip"
$ChecksumAsset = "$Asset.sha256"

$BaseUrl = if ($Version -eq "latest") {
  "https://github.com/$Repo/releases/latest/download"
} else {
  "https://github.com/$Repo/releases/download/$Version"
}

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("codegraph-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TmpDir | Out-Null

try {
  $ZipPath = Join-Path $TmpDir $Asset
  $ChecksumPath = Join-Path $TmpDir $ChecksumAsset

  Write-Host "Downloading $Asset from $BaseUrl..."
  Invoke-WebRequest -Uri "$BaseUrl/$Asset" -OutFile $ZipPath

  Write-Host "Verifying SHA-256 checksum ($ChecksumAsset)..."
  Invoke-WebRequest -Uri "$BaseUrl/$ChecksumAsset" -OutFile $ChecksumPath
  $ExpectedLine = (Get-Content -Path $ChecksumPath -Raw).Trim()
  $ExpectedHash = ($ExpectedLine -split '\s+')[0].Trim().ToLowerInvariant()
  if ($ExpectedHash -notmatch '^[0-9a-f]{64}$') {
    throw "Invalid SHA-256 checksum file format in $ChecksumAsset"
  }
  $ActualHash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($ActualHash -ne $ExpectedHash) {
    throw "SHA-256 checksum mismatch for ${Asset}: expected $ExpectedHash, got $ActualHash"
  }

  Expand-Archive -Path $ZipPath -DestinationPath $TmpDir -Force
  New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
  Copy-Item -Path (Join-Path $TmpDir $BinName) -Destination (Join-Path $InstallDir $BinName) -Force

  Write-Host "Verified and installed codegraph ($Target) to $(Join-Path $InstallDir $BinName)"
  Write-Host "Ensure $InstallDir is in your PATH, then run: codegraph setup --harness auto"
} finally {
  Remove-Item -Path $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
}
