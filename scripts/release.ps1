param(
  [string]$Notes = "",
  [switch]$Publish
)

$ErrorActionPreference = 'Stop'
$envFile = if ($env:NEAT_SIGNING_ENV) { $env:NEAT_SIGNING_ENV } else { Join-Path $HOME '.gemini\config\neat-updater.env' }
if (-not (Test-Path $envFile)) {
  throw "Missing signing config: $envFile"
}

foreach ($line in Get-Content $envFile) {
  if ($line -match '^\s*([^#=\s]+)\s*=\s*(.+)\s*$') {
    Set-Item -Path "Env:$($matches[1])" -Value $matches[2].Trim()
  }
}
if (-not $env:TAURI_SIGNING_PRIVATE_KEY -and $env:TAURI_SIGNING_PRIVATE_KEY_PATH) {
  $env:TAURI_SIGNING_PRIVATE_KEY = $env:TAURI_SIGNING_PRIVATE_KEY_PATH
}

$conf = Get-Content 'D:\neat\src-tauri\tauri.conf.json' -Raw | ConvertFrom-Json
$ver = $conf.version
$bundleDir = 'D:\neat\src-tauri\target\release\bundle\nsis'
$exePath = Join-Path $bundleDir "Neat_${ver}_x64-setup.exe"
$sigPath = "$exePath.sig"
$latestPath = Join-Path $bundleDir 'latest.json'

Write-Host "Building signed Neat v$ver..."
cmd.exe /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul && cd /d D:\neat && npm.cmd run tauri -- build --bundles nsis'
if ($LASTEXITCODE -ne 0) {
  throw "Build failed ($LASTEXITCODE)"
}
if (-not (Test-Path $exePath) -or -not (Test-Path $sigPath)) {
  throw "Expected signed artifacts missing: $exePath / $sigPath"
}

$sig = (Get-Content $sigPath -Raw).Trim()
$latest = @{
  version = $ver
  notes = if ($Notes) { $Notes } else { "Neat v$ver" }
  pub_date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
  platforms = @{
    "windows-x86_64" = @{
      signature = $sig
      url = "https://github.com/4rika/neat/releases/download/v$ver/Neat_${ver}_x64-setup.exe"
    }
  }
} | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText($latestPath, $latest, (New-Object System.Text.UTF8Encoding($false)))
Write-Host "Generated $latestPath"

if ($Publish) {
  $tag = "v$ver"
  $releaseNotes = if ($Notes) { $Notes } else { "Neat $tag" }
  & gh release create $tag $exePath $sigPath $latestPath --title "Neat $tag" --notes $releaseNotes
  if ($LASTEXITCODE -ne 0) {
    throw "gh release create failed ($LASTEXITCODE)"
  }
  Write-Host "Published GitHub release $tag with latest.json!"
}
