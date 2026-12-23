[CmdletBinding()]
param(
  [ValidatePattern('^[0-9]+$')][string]$RunId = '0',
  [ValidatePattern('^[0-9a-f]{40}$')][string]$Source = (git -C "$PSScriptRoot/.." rev-parse HEAD)
)

$ErrorActionPreference = 'Stop'
Push-Location "$PSScriptRoot/.."
try {
  if ((nsh --version) -notmatch '^nsh 0\.10\.1 ') { throw 'Expected NSH 0.10.1' }
  python scripts/build-icon.py
  if ($LASTEXITCODE) { throw 'Icon generation failed' }
  Push-Location apps/workbench
  try {
    nsh build --release
    if ($LASTEXITCODE) { throw 'NSH bytecode build failed' }
  } finally { Pop-Location }

  $rc = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\rc.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
  if (-not $rc) { throw 'Windows SDK resource compiler not found' }
  Push-Location assets
  try {
    @"
#pragma code_page(65001)
1 ICON "huige.ico"
1 VERSIONINFO
FILEVERSION 0,1,0,0
PRODUCTVERSION 0,1,0,0
FILEOS 0x40004L
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "素笺 · Vellum"
      VALUE "ProductName", "Vellum"
      VALUE "OriginalFilename", "Vellum.exe"
      VALUE "Comments", "Source: $Source"
      VALUE "FileVersion", "0.1.0"
      VALUE "ProductVersion", "Actions run: $RunId"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"@ | Set-Content app.rc -Encoding utf8
    & $rc.FullName /nologo /fo huige.res app.rc
    if ($LASTEXITCODE) { throw 'Resource compilation failed' }
  } finally { Pop-Location }

  $res = (Resolve-Path assets/huige.res).Path
  $target = Join-Path $PWD 'apps/workbench/windows/target'
  cargo rustc --locked --manifest-path apps/workbench/windows/Cargo.toml --target-dir $target --bin Vellum --release -- -C "link-arg=$res"
  if ($LASTEXITCODE) { throw 'Windows EXE build failed' }
  New-Item -ItemType Directory -Force dist/single | Out-Null
  Copy-Item -LiteralPath "$target/release/Vellum.exe" -Destination dist/single/Vellum.exe
} finally { Pop-Location }
