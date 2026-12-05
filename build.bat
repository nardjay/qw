@echo off
rem rebuild qw itself and update every copy of qw.exe
cd /d "%~dp0"
cargo build --release || goto :fail
copy /y target\release\qw.exe qw.exe >nul || goto :fail
copy /y target\release\qw.exe "%LOCALAPPDATA%\Microsoft\WindowsApps\qw.exe" >nul || goto :fail
echo done - qw.exe is up to date everywhere
exit /b 0
:fail
echo build failed - see the messages above
exit /b 1
