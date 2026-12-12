# Kestrel OS installer for Windows.
#
#   irm https://kestrel-site-production.up.railway.app/install.ps1 | iex
#
# Set $env:KESTREL_VERSION = "v0.1.0" first to pin a release.
# Every download is verified against the release's SHA256SUMS before it runs.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$repo = if ($env:KESTREL_REPO) { $env:KESTREL_REPO } else { 'clujkeebs/kestrel' }
$api = if ($env:KESTREL_API) { $env:KESTREL_API } else { "https://api.github.com/repos/$repo/releases" }

function Say($msg) { Write-Host "▲ $msg" -ForegroundColor DarkYellow }
function Fail($msg) { Write-Host "✗ $msg" -ForegroundColor Red; exit 1 }

try {
  if ($env:KESTREL_VERSION) { $release = Invoke-RestMethod "$api/tags/$($env:KESTREL_VERSION)" }
  else { $release = Invoke-RestMethod "$api`?per_page=10" | Where-Object { -not $_.draft } | Select-Object -First 1 }
} catch { Fail "Couldn't reach GitHub. Check your connection and try again." }
if (-not $release) { Fail "No installers published yet. Build from source: https://github.com/$repo#run-it" }

$arch = if ([Environment]::Is64BitOperatingSystem) { if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'arm64' } else { 'x64' } } else { Fail 'Kestrel needs 64-bit Windows.' }
$asset = $release.assets | Where-Object { $_.name -like "*_$arch-setup.exe" } | Select-Object -First 1
if (-not $asset) { $asset = $release.assets | Where-Object { $_.name -like "*_$arch*.msi" } | Select-Object -First 1 }
if (-not $asset) { Fail "This release has no Windows $arch installer yet." }
$sums = $release.assets | Where-Object { $_.name -eq 'SHA256SUMS' } | Select-Object -First 1
if (-not $sums) { Fail "This release has no SHA256SUMS yet, so the download can't be verified. Try again in a few minutes." }

$dir = Join-Path $env:TEMP ("kestrel-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $dir | Out-Null
try {
  $file = Join-Path $dir $asset.name
  Say "Downloading $($asset.name)"
  Invoke-WebRequest $asset.browser_download_url -OutFile $file -UseBasicParsing
  $sumFile = Join-Path $dir 'SHA256SUMS'
  Invoke-WebRequest $sums.browser_download_url -OutFile $sumFile -UseBasicParsing
  $line = Get-Content $sumFile | Where-Object { ($_ -split '\s+')[1] -replace '^\*', '' -eq $asset.name } | Select-Object -First 1
  if (-not $line) { Fail "$($asset.name) is not listed in SHA256SUMS — refusing to install." }
  $expected = ($line -split '\s+')[0].ToLower()
  $actual = (Get-FileHash $file -Algorithm SHA256).Hash.ToLower()
  if ($expected -ne $actual) { Fail "Checksum mismatch for $($asset.name) — refusing to install. Please report this." }
  Say 'Checksum verified'

  Say 'Installing…'
  if ($file -like '*.msi') { Start-Process msiexec.exe -ArgumentList "/i `"$file`" /passive" -Wait }
  else { Start-Process $file -ArgumentList '/S' -Wait }
  Say 'Kestrel is ready — find "Kestrel OS" in the Start menu. Stop renting apps. Mutate your OS.'
} finally {
  Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
}
