$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$run = gh run list --workflow windows-build.yml --branch main --status success --limit 1 --json databaseId --jq '.[0].databaseId'
if ($LASTEXITCODE -ne 0 -or !$run) { throw 'No successful Windows build found. Run gh auth login if needed.' }
New-Item -ItemType Directory -Force dist | Out-Null
gh run download $run --name huige-windows-x64 --dir dist
if ($LASTEXITCODE -ne 0) { throw 'Download failed' }
Write-Host "EXE: $(Join-Path (Get-Location) 'dist/huige.exe')"
