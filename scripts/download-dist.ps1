param(
  [string]$Branch = '',
  [string]$RunId = ''
)

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

if (-not $RunId) {
  if (-not $Branch) {
    $Branch = (git rev-parse --abbrev-ref HEAD).Trim()
  }
  $RunId = gh run list -R haotemans/huige --workflow windows-build.yml --branch $Branch --status success --limit 1 --json databaseId --jq '.[0].databaseId'
  if ($LASTEXITCODE -ne 0 -or !$RunId) {
    throw "No successful Windows EXE build found for branch '$Branch'. Run 'gh auth login' or pass -RunId."
  }
}

if (Test-Path dist) {
  Remove-Item -Recurse -Force dist
}
New-Item -ItemType Directory -Force dist | Out-Null

gh run download $RunId -R haotemans/huige -n huige-windows-x64 -D dist
if ($LASTEXITCODE -ne 0) {
  throw "Failed to download huige-windows-x64 from run $RunId"
}

Write-Host "EXE: $(Join-Path (Get-Location) 'dist\Huige.exe')"
if (Test-Path 'dist\VERSION.txt') {
  Get-Content 'dist\VERSION.txt'
}
