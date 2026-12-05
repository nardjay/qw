@echo off
title qw tester — checking that everything still works
cd /d "%~dp0"
setlocal enabledelayedexpansion
set fails=0
set total=0

for %%f in (tests\*.qw) do (
    set /a total+=1
    qw run "%%f" > "%TEMP%\qw_test_out.txt" 2>&1
    if exist "%%~dpnf.expected" (
        fc "%TEMP%\qw_test_out.txt" "%%~dpnf.expected" >nul 2>&1
        if errorlevel 1 (
            echo FAIL: %%f   ^(output changed — tell qw what you saw^)
            set /a fails+=1
        ) else (
            echo pass: %%f
        )
    ) else (
        echo FAIL: %%f   ^(no .expected file next to it^)
        set /a fails+=1
    )
)

del /q test-out.txt >nul 2>&1
echo.
if %fails%==0 (
    echo ALL %total% TESTS PASS — qw is healthy
) else (
    echo %fails% of %total% tests FAILED — show the output to qw
)
echo.
pause
