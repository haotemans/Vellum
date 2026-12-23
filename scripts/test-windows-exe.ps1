[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$Directory,
  [Parameter(Mandatory)][string]$RunId,
  [Parameter(Mandatory)][string]$Source
)

$ErrorActionPreference = 'Stop'
$files = @(Get-ChildItem -LiteralPath $Directory -Force)
if ($files.Count -ne 1 -or $files[0].Name -cne 'Vellum.exe' -or $files[0].PSIsContainer) {
  throw 'Expected exactly one Vellum.exe'
}
$exe = $files[0].FullName
$info = $files[0].VersionInfo
if ($info.OriginalFilename -cne 'Vellum.exe' -or $info.ProductName -cne 'Vellum' -or $info.FileDescription -cne '素笺 · Vellum') {
  throw 'Unexpected Windows product name or file description'
}
if ($info.ProductVersion -cne "Actions run: $RunId" -or $info.Comments -cne "Source: $Source") {
  throw "Unexpected version: $($info.ProductVersion), $($info.Comments)"
}
$original = $env:LOCALAPPDATA
$testRoot = Join-Path ([IO.Path]::GetTempPath()) ("Huige smoke " + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $testRoot | Out-Null
try {
  $env:LOCALAPPDATA = $testRoot
  $dir = & $exe --cli --data-dir | Out-String
  if ($LASTEXITCODE -ne 0 -or $dir.Trim() -ne (Join-Path $testRoot 'Huige')) {
    throw "Unexpected data directory: $dir"
  }
  $json = & $exe --cli agent snapshot | Out-String
  if ($LASTEXITCODE -ne 0) { throw 'Embedded CLI failed' }
  $snapshot = $json | ConvertFrom-Json
  if ($snapshot.version -ne 0 -or $null -eq $snapshot.board) { throw 'Invalid initial snapshot' }
  python "$PSScriptRoot/test-windows-agent-studio.py" $exe $testRoot
  if ($LASTEXITCODE) { throw 'Bundled Agent Runtime smoke test failed' }
  if (@(Get-ChildItem -LiteralPath $Directory -Force).Count -ne 1) { throw 'Unexpected sidecar files' }
  Write-Host "PASS: single Vellum.exe, $Source, run $RunId, isolated Core snapshot"
} finally {
  $env:LOCALAPPDATA = $original
  Remove-Item -LiteralPath $testRoot -Recurse -Force
}
