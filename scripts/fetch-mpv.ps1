<#
.SYNOPSIS
  Fetches the standard x86_64 (non-AVX2 / non-v3) libmpv-2.dll and the signed
  LunarG Vulkan Loader (vulkan-1.dll) into src-tauri/resources/.

.DESCRIPTION
  Machine-agnostic helper for building CinemaFlow from source on Windows 10/11.
  Uses relative repository paths and $env:TEMP so no drive letters are hardcoded.
  Requires internet access and PowerShell 5.1+.
#>
[CmdletBinding()]
param(
  [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutDir)) {
  $OutDir = Join-Path $RepoRoot "src-tauri\resources"
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$TempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("cinemaflow_mpv_" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TempRoot | Out-Null

try {
  Write-Host "[1/4] Querying latest shinchiro/mpv-winbuild-cmake release..."
  $rel = Invoke-RestMethod `
    -Uri "https://api.github.com/repos/shinchiro/mpv-winbuild-cmake/releases/latest" `
    -Headers @{ "User-Agent" = "CinemaFlow-FetchScript" }

  # Strictly select the baseline x86_64 build (exclude x86_64-v3 / AVX2 builds).
  $asset = $rel.assets |
    Where-Object { $_.name -match '^mpv-dev-x86_64-\d.*\.7z$' -and $_.name -notmatch 'v3' } |
    Select-Object -First 1

  if (-not $asset) {
    throw "Could not locate standard non-v3 mpv-dev-x86_64-*.7z asset in release $($rel.tag_name)."
  }

  $archivePath = Join-Path $TempRoot $asset.name
  Write-Host "[2/4] Downloading $($asset.name) ($([math]::Round($asset.size / 1MB, 1)) MiB)..."
  Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $archivePath -UseBasicParsing

  # Use system 7z if available; otherwise fetch standalone 7zr.exe into temp dir.
  $sevenZip = (Get-Command 7z -ErrorAction SilentlyContinue).Source
  if (-not $sevenZip) {
    $sevenZip = Join-Path $TempRoot "7zr.exe"
    Write-Host "      Downloading temporary 7zr.exe extractor..."
    Invoke-WebRequest -Uri "https://www.7-zip.org/a/7zr.exe" -OutFile $sevenZip -UseBasicParsing
  }

  $extractDir = Join-Path $TempRoot "mpv_extract"
  & $sevenZip e $archivePath "-o$extractDir" -y libmpv-2.dll | Out-Null
  if ($LASTEXITCODE -ne 0) {
    throw "Failed to extract libmpv-2.dll (exit code $LASTEXITCODE)."
  }

  $mpvDll = Get-ChildItem $extractDir -Recurse -Filter "libmpv-2.dll" | Select-Object -First 1
  if (-not $mpvDll) {
    throw "libmpv-2.dll was not found inside $($asset.name)."
  }

  $mpvDest = Join-Path $OutDir "libmpv-2.dll"
  Copy-Item $mpvDll.FullName $mpvDest -Force

  $peBytes = [System.IO.File]::ReadAllBytes($mpvDest)
  $peOff = [System.BitConverter]::ToInt32($peBytes, 0x3C)
  $machine = [System.BitConverter]::ToUInt16($peBytes, $peOff + 4)
  if ($machine -ne 0x8664) {
    Remove-Item $mpvDest -Force -ErrorAction SilentlyContinue
    throw ("Unexpected PE machine type 0x{0:X4}; expected 0x8664 (x86_64)." -f $machine)
  }

  $mpvHash = (Get-FileHash $mpvDest -Algorithm SHA256).Hash
  Write-Host "      Installed libmpv-2.dll ($($mpvDll.Length) bytes, SHA256=$mpvHash)"

  Write-Host "[3/4] Fetching official signed LunarG Vulkan Loader (vulkan-1.dll)..."
  $vkInfo = Invoke-RestMethod -Uri "https://vulkan.lunarg.com/sdk/latest/windows.json" -TimeoutSec 15
  $vkVer = $vkInfo.windows
  if ([string]::IsNullOrWhiteSpace($vkVer)) {
    throw "Could not resolve latest Vulkan SDK version from lunarg.com."
  }

  $vkZip = Join-Path $TempRoot "VulkanRT-X64-$vkVer-Components.zip"
  $vkUrl = "https://sdk.lunarg.com/sdk/download/$vkVer/windows/VulkanRT-X64-$vkVer-Components.zip"
  Invoke-WebRequest -Uri $vkUrl -OutFile $vkZip -UseBasicParsing

  $vkExt = Join-Path $TempRoot "vk_extract"
  Expand-Archive -Path $vkZip -DestinationPath $vkExt -Force
  $vkDll = Get-ChildItem $vkExt -Recurse -Filter "vulkan-1.dll" |
    Where-Object { $_.FullName -notmatch 'x86|32|SysWOW64' } |
    Select-Object -First 1

  if (-not $vkDll) {
    throw "x64 vulkan-1.dll not found in $vkZip."
  }

  $vkDest = Join-Path $OutDir "vulkan-1.dll"
  Copy-Item $vkDll.FullName $vkDest -Force
  $sig = Get-AuthenticodeSignature $vkDest
  if ($sig.Status -ne "Valid") {
    Remove-Item $vkDest -Force -ErrorAction SilentlyContinue
    throw "vulkan-1.dll Authenticode signature check failed: $($sig.Status)"
  }

  $vkHash = (Get-FileHash $vkDest -Algorithm SHA256).Hash
  Write-Host "      Installed vulkan-1.dll ($($vkDll.Length) bytes, signer=$($sig.SignerCertificate.Subject), SHA256=$vkHash)"

  Write-Host "[4/4] Done. Native runtime binaries are ready in: $OutDir"
}
finally {
  if (Test-Path $TempRoot) {
    Remove-Item -Recurse -Force $TempRoot -ErrorAction SilentlyContinue
  }
}
