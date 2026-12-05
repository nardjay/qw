@echo off
title qw installer — one double-click and the machine knows qw
echo.
echo   qw installer
echo   ============
echo   This copies qw to its own home folder, adds it to the Start Menu,
echo   and teaches Windows that .qw files are qw programs.
echo   No admin rights needed - everything stays in your user folder.
echo.

set "QWHOME=%LOCALAPPDATA%\Programs\qw"
echo   installing to: %QWHOME%
if not exist "%QWHOME%" mkdir "%QWHOME%"

echo   [1/5] copying qw...
copy /y "%~dp0qw.exe"  "%QWHOME%\qw.exe"  >nul
copy /y "%~dp0qw.ico"  "%QWHOME%\qw.ico"  >nul 2>nul
copy /y "%~dp0play.bat" "%QWHOME%\play.bat" >nul 2>nul
copy /y "%~dp0START-HERE.md" "%QWHOME%" >nul 2>nul
copy /y "%~dp0README.md" "%QWHOME%" >nul 2>nul
if exist "%~dp0tests"     xcopy "%~dp0tests"     "%QWHOME%\tests"     /i /q /y >nul
if exist "%~dp0examples"  xcopy "%~dp0examples"  "%QWHOME%\examples"  /i /q /y >nul

echo   [2/5] making "qw" work in any terminal...
powershell -NoProfile -Command "$p=[Environment]::GetEnvironmentVariable('Path','User'); if($p -notlike '*Programs\qw*'){[Environment]::SetEnvironmentVariable('Path', $p.TrimEnd(';')+';%LOCALAPPDATA%\Programs\qw','User'); 'added to PATH'} else {'already in PATH'}"

echo   [3/5] teaching Windows: .qw = qw file...
reg add "HKCU\Software\Classes\.qw" /ve /d "qw.SourceFile" /f >nul
reg add "HKCU\Software\Classes\qw.SourceFile" /ve /d "qw Source File" /f >nul
reg add "HKCU\Software\Classes\qw.SourceFile\DefaultIcon" /ve /d "%QWHOME%\qw.ico" /f >nul 2>nul
reg add "HKCU\Software\Classes\qw.SourceFile\shell\open\command" /ve /d "notepad.exe \"%%1\"" /f >nul
reg add "HKCU\Software\Classes\qw.SourceFile\shell\run\command" /ve /d "\"%QWHOME%\qw.exe\" run \"%%1\" %%*" /f >nul
reg add "HKCU\Software\Classes\qw.SourceFile\shell\run" /ve /d "Run with qw" /f >nul

echo   [4/5] Start Menu shortcut for the playground...
powershell -NoProfile -Command "$s=(New-Object -ComObject WScript.Shell).CreateShortcut([Environment]::GetFolderPath('StartMenu')+'\Programs\qw playground.lnk'); $s.TargetPath='%QWHOME%\play.bat'; $s.WorkingDirectory='%QWHOME%'; $s.IconLocation='%QWHOME%\qw.ico,0'; $s.Save()"

echo   [5/5] done!
echo.
echo   Installed. From now on:
echo     - double-click any .qw file -^> it opens in Notepad
echo     - right-click a .qw file -^> Run with qw
echo     - Start Menu -^> "qw playground" -^> the coding window
echo     - open a NEW terminal and type:  qw
echo       (existing terminals need to be reopened first)
echo.
echo   Press any key to open the playground and try it.
echo.
pause >nul
start "" "%QWHOME%\play.bat"
