$ErrorActionPreference = "Stop"

$Repo = "y-wenbin/the-cartographer"
$BinName = "the-cartographer.exe"
$InstallDir = if ($env:CARTOGRAPHER_INSTALL_DIR) { $env:CARTOGRAPHER_INSTALL_DIR } elseif ($env:CODEGRAPH_INSTALL_DIR) { $env:CODEGRAPH_INSTALL_DIR } else { Join-Path $HOME ".local\bin" }
$Version = if ($env:CARTOGRAPHER_VERSION) { $env:CARTOGRAPHER_VERSION } elseif ($env:CODEGRAPH_VERSION) { $env:CODEGRAPH_VERSION } else { "latest" }

# Their files have the old name
if ($Version -match '^v?(0\.[0-2](\..*)?)$') {
  throw "Versions before 0.3.0 are installed with their own script: https://raw.githubusercontent.com/$Repo/v$($Matches[1])/install.ps1"
}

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

$Asset = "the-cartographer-$Target.zip"
$ChecksumAsset = "$Asset.sha256"

$BaseUrl = if ($Version -eq "latest") {
  "https://github.com/$Repo/releases/latest/download"
} else {
  "https://github.com/$Repo/releases/download/$Version"
}

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("cartographer-install-" + [Guid]::NewGuid().ToString("N"))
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

  Write-Host "Verified and installed the-cartographer ($Target) to $(Join-Path $InstallDir $BinName)"
  # The Cartographer was called CodeGraph. Coding tools that were set up then still start `codegraph`.
  # Other products have that command too. Ours has this line of its `--help`, before and after the rename. We only
  # look for it in the file, because running a program that we don't know could do anything.
  $OldBin = Join-Path $InstallDir "codegraph.exe"
  $HelpLine = "Report design-to-code drift across Figma, Framer, Claude Artifacts, and local prototypes"
  if (Test-Path -Path $OldBin -PathType Leaf) {
    # Latin-1 gives every byte one character
    $OldText = [System.Text.Encoding]::GetEncoding(28591).GetString([System.IO.File]::ReadAllBytes($OldBin))
    if ($OldText.Contains($HelpLine)) {
      Copy-Item -Path (Join-Path $InstallDir $BinName) -Destination $OldBin -Force
      Write-Host "Replaced $OldBin with a copy of it"
    } else {
      Write-Host "Left $OldBin alone, because it is not a program that this script installed"
    }
  }

  Write-Host "Ensure $InstallDir is in your PATH, then run: the-cartographer setup --harness auto"
} finally {
  Remove-Item -Path $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
}
