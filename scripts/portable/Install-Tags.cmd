@echo off
setlocal
if not exist "%~dp0portable.flag" (
  echo portable.flag was not found. This installer is for the portable bundle only.
  pause
  exit /b 1
)
set "catalog=%~1"
if not defined catalog set "catalog=%~dp0tags.sqlite"
if not exist "%catalog%" (
  echo Drop tags.sqlite onto Install-Tags.cmd, or put tags.sqlite beside huige-cli.exe.
  pause
  exit /b 1
)
if not exist "%~dp0huige-cli.exe" (
  echo huige-cli.exe is missing. Extract the entire portable package first.
  pause
  exit /b 1
)
if exist "%~dp0data\databases\tags.sqlite" (
  choice /M "Replace the portable tag library"
  if errorlevel 2 exit /b 1
  if not errorlevel 1 exit /b 1
)
"%~dp0huige-cli.exe" tag install "%catalog%"
set "status=%errorlevel%"
pause
exit /b %status%
