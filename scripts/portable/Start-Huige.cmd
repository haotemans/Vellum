@echo off
setlocal
pushd "%~dp0" || exit /b 1
start "" "%~dp0huige.exe"
popd
