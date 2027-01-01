@echo off
setlocal
pushd "%~dp0lite-aim" || exit /b 1
echo Building Lite Aim with custom crosshair and in-game stretch...
echo First build needs access to crates.io. Please wait.
cargo build --release --locked --target-dir target
if errorlevel 1 goto failed
copy /y "target\release\lite-aim.exe" "..\lite-aim-custom.exe" >nul
if errorlevel 1 goto failed
popd
start "" "%~dp0lite-aim-custom.exe"
exit /b 0

:failed
popd
echo Build or copy failed. Check the error above, Cargo and internet access.
echo If lite-aim-custom.exe is open, close it before rebuilding.
pause
exit /b 1
