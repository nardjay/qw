@echo off
title tic-tac-toe — you are X, the computer is O
cd /d "%~dp0"
qw.exe run "%~dp0examples\tictactoe.qw"
echo.
pause
