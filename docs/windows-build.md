# Windows EXE
Push main or manually dispatch Windows EXE. After successful build, from project root run `powershell -ExecutionPolicy Bypass -File scripts/download-dist.ps1` (GitHub CLI installed and authenticated). Downloads latest successful main build into dist/huige.exe; may be older than current main if current build fails. No scheduled trigger. Compilation is not visual QA.
