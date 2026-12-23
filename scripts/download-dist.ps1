[CmdletBinding()]
param(
  [string]$Branch = '',
  [ValidatePattern('^[0-9]+$')]
  [string]$RunId,
  [switch]$Portable
)

$ErrorActionPreference = 'Stop'
$repo = 'haotemans/Vellum'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$artifact = if ($Portable) { 'huige-windows-portable-x64' } else { 'huige-windows-x64' }

if (-not $RunId) {
  if (-not $Branch) {
    $Branch = git -C $root rev-parse --abbrev-ref HEAD
    if ($LASTEXITCODE -ne 0 -or -not $Branch) {
      throw 'Cannot determine the current branch. Pass -RunId explicitly.'
    }
    $Branch = $Branch.Trim()
    if ($Branch -eq 'HEAD') { throw 'Detached HEAD. Pass -RunId explicitly.' }
  }
  $RunId = gh run list -R $repo --workflow windows-build.yml "--branch=$Branch" --status success --limit 1 --json databaseId --jq '.[0].databaseId'
  if ($LASTEXITCODE -ne 0 -or $RunId -notmatch '^[0-9]+$') {
    throw "No successful Windows EXE build found for branch '$Branch'. Check GitHub CLI login or pass -RunId."
  }
}

$dist = Join-Path $root 'dist'
[void][IO.Directory]::CreateDirectory($dist)
if ((Get-Item -LiteralPath $dist -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
  throw "Refusing to use a linked output directory: $dist"
}
$target = Join-Path $dist "$artifact-$RunId"
if (Test-Path -LiteralPath $target) {
  throw "Already exists; nothing was changed: $target"
}

# Download to a new sibling directory. Never write into an earlier extraction.
$stage = Join-Path $dist ('.download-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null
try {
  gh run download $RunId -R $repo -n $artifact -D $stage
  if ($LASTEXITCODE -ne 0) { throw "Failed to download $artifact from run $RunId." }

  $single = -not $Portable -and -not (Test-Path -LiteralPath (Join-Path $stage 'VERSION.txt'))
  # Historical packages still use the original executable name.
  $exeName = if ($single -and (Test-Path -LiteralPath (Join-Path $stage 'Vellum.exe'))) { 'Vellum.exe' } else { 'Huige.exe' }
  $required = @($exeName)
  if (-not $single) { $required += @('huige-cli.exe', 'VERSION.txt', 'nsh/app.json', 'nsh/bundle.nshc') }
  if ($Portable) { $required += @('portable.flag', 'Start-Huige.cmd', 'Install-Tags.cmd', 'data/README.txt') }
  foreach ($name in $required) {
    $file = Join-Path $stage $name
    if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or
        (Get-Item -LiteralPath $file).Length -eq 0) {
      throw "Artifact is incomplete: $name"
    }
  }
  if ($single) {
    if (@(Get-ChildItem -LiteralPath $stage -Force).Count -ne 1) { throw 'Unexpected files in single EXE artifact' }
    $info = (Get-Item -LiteralPath (Join-Path $stage $exeName)).VersionInfo
    $version = @($info.Comments, $info.ProductVersion)
  } else {
    $version = Get-Content -LiteralPath (Join-Path $stage 'VERSION.txt')
  }
  if ($version -cnotcontains "Actions run: $RunId" -or
      -not ($version -cmatch '^Source: [0-9a-f]{40}$')) {
    throw 'Artifact version does not match the requested Actions run.'
  }

  # Directory.Move on the same volume fails if another download already won.
  [IO.Directory]::Move($stage, $target)
  Write-Host "EXE: $(Join-Path $target $exeName)"
  $version | Write-Host
} finally {
  # Only the temporary directory created above is eligible for cleanup.
  if (Test-Path -LiteralPath $stage) {
    Remove-Item -LiteralPath $stage -Recurse -Force
  }
}
