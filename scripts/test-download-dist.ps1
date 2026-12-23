$ErrorActionPreference = 'Stop'
# Run the actual entry point with a controlled gh command. No network or app data.
$testRoot = Join-Path ([IO.Path]::GetTempPath()) ("huige-$([guid]::NewGuid().ToString('N'))")
$scriptPath = Join-Path $testRoot 'scripts/download-dist.ps1'
$legacy = Join-Path $testRoot 'dist/portable-old/data/projects'
$sentinel = Join-Path $legacy 'draft.txt'
$originalLocation = $PWD.Path
$global:HuigeDistTestMode = 'success'
$global:HuigeDistTestDownloads = 0

function Assert($ok, $message) {
  if (-not $ok) { throw $message }
}

function gh {
  $parts = $args
  Assert ($parts -contains 'haotemans/Vellum') 'unexpected repository'
  Assert ($parts[0] -eq 'run') 'unexpected gh invocation'
  if ($parts[1] -eq 'list') {
    Assert ($parts -contains '--branch=feature/test') 'branch not forwarded'
    $global:LASTEXITCODE = 0
    return '105'
  }
  Assert ($parts[1] -eq 'download') 'unexpected gh command'
  $global:HuigeDistTestDownloads++
  $run = $parts[2]
  $artifact = $parts[[array]::IndexOf($parts, '-n') + 1]
  $destination = $parts[[array]::IndexOf($parts, '-D') + 1]
  Assert ((Split-Path -Leaf $destination) -like '.download-*') 'not staged'
  if ($global:HuigeDistTestMode -eq 'fail') {
    Set-Content -LiteralPath (Join-Path $destination 'partial') -Value 'unfinished download'
    $global:LASTEXITCODE = 1
    return
  }
  if ($global:HuigeDistTestMode -in @('no-version','extra-file')) {
    Set-Content -LiteralPath (Join-Path $destination 'Vellum.exe') -Value 'no version metadata'
    if ($global:HuigeDistTestMode -eq 'extra-file') {
      Set-Content -LiteralPath (Join-Path $destination 'unexpected') -Value 'extra'
    }
    $global:LASTEXITCODE = 0
    return
  }
  $files = @('Huige.exe','huige-cli.exe','nsh/app.json','nsh/bundle.nshc')
  if ($artifact -eq 'huige-windows-portable-x64') {
    $files += @('portable.flag','Start-Huige.cmd','Install-Tags.cmd','data/README.txt')
  }
  foreach ($name in $files) {
    if ($global:HuigeDistTestMode -eq 'missing' -and $name -eq 'nsh/bundle.nshc') { continue }
    $file = Join-Path $destination $name
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $file))
    Set-Content -LiteralPath $file -Value 'fixture'
  }
  if ($global:HuigeDistTestMode -eq 'wrong-run') { $run = '999' }
  Set-Content -LiteralPath (Join-Path $destination 'VERSION.txt') -Value @(
    'Source: 0123456789abcdef0123456789abcdef01234567', "Actions run: $run")
  $global:LASTEXITCODE = 0
}

function ExpectFailure([scriptblock]$call, [string]$message) {
  try { & $call }
  catch {
    Assert ($_.Exception.Message -like "*$message*") "Unexpected failure: $_"
    return
  }
  throw "Expected failure containing '$message'"
}

try {
  [void][IO.Directory]::CreateDirectory((Split-Path -Parent $scriptPath))
  Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'download-dist.ps1') -Destination $scriptPath
  [void][IO.Directory]::CreateDirectory($legacy)
  Set-Content -LiteralPath $sentinel -Value 'preserve original draft'

  & $scriptPath -RunId 101
  $new = Join-Path $testRoot 'dist/huige-windows-x64-101'
  Assert (Test-Path -LiteralPath (Join-Path $new 'Huige.exe') -PathType Leaf) 'normal package missing'
  $newSentinel = Join-Path $new 'my-file.txt'
  Set-Content -LiteralPath $newSentinel -Value 'preserve an existing download'
  $before = $global:HuigeDistTestDownloads
  ExpectFailure { & $scriptPath -RunId 101 } 'Already exists'
  Assert ($global:HuigeDistTestDownloads -eq $before) 'repeat should not download'

  $global:HuigeDistTestMode = 'fail'
  ExpectFailure { & $scriptPath -RunId 102 } 'Failed to download'
  $global:HuigeDistTestMode = 'missing'
  ExpectFailure { & $scriptPath -RunId 103 } 'Artifact is incomplete'
  $global:HuigeDistTestMode = 'wrong-run'
  ExpectFailure { & $scriptPath -RunId 104 } 'does not match'
  $global:HuigeDistTestMode = 'success'
  & $scriptPath -Branch feature/test -Portable
  $portable = Join-Path $testRoot 'dist/huige-windows-portable-x64-105'
  Assert (Test-Path -LiteralPath (Join-Path $portable 'portable.flag')) 'portable marker missing'

  $global:HuigeDistTestMode = 'no-version'
  ExpectFailure { & $scriptPath -RunId 106 } 'does not match'
  $global:HuigeDistTestMode = 'extra-file'
  ExpectFailure { & $scriptPath -RunId 107 } 'Unexpected files'
  foreach ($run in 102, 103, 104, 106, 107) {
    Assert (-not (Test-Path -LiteralPath (Join-Path $testRoot "dist/huige-windows-x64-$run"))) "published failed run $run"
  }
  Assert ((Get-Content -LiteralPath $sentinel -Raw).Trim() -eq 'preserve original draft') 'legacy draft changed'
  Assert ((Get-Content -LiteralPath $newSentinel -Raw).Trim() -eq 'preserve an existing download') 'existing package changed'
  Assert (-not (Get-ChildItem -LiteralPath (Join-Path $testRoot 'dist') -Force -Filter '.download-*')) 'staging residue'
  Assert ($PWD.Path -eq $originalLocation) 'caller location changed'
  Write-Host 'PASS: single EXE metadata and layout failures, legacy packages, duplicate, failed download, missing files, wrong run, branch lookup and data preservation.'
} finally {
  if (Test-Path -LiteralPath $testRoot) { Remove-Item -LiteralPath $testRoot -Recurse -Force }
  Remove-Variable -Scope Global -Name HuigeDistTestMode,HuigeDistTestDownloads
}
