@echo off
title qw - friendly language that becomes Rust
cd /d "%~dp0"
echo ============================================
echo   qw  -  translate .qw files to real Rust
echo ============================================
echo.
echo   qw run   examples\hello.qw      translate, compile and run
echo   qw check examples\hello.qw      check a file for mistakes
echo   qw show  examples\hello.qw      show the generated Rust
echo   qw build examples\hello.qw      make a standalone .exe
echo.
echo   Example programs are in the examples folder.
echo   Edit .qw files with Notepad or VS Code.
echo.
target\release\qw.exe run examples\hello.qw
echo.
pause
