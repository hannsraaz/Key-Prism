@echo off
cd /d "%~dp0"
if not exist "target\release\acer-rgb-single-zone.exe" (
    powershell.exe -NoProfile -File ".\cargo-rgb.ps1" build --release --locked
    if errorlevel 1 exit /b 1
)
start "" "target\release\acer-rgb-single-zone.exe" --live
