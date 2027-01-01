@echo off
setlocal DisableDelayedExpansion
set "NO_COLOR="
set "TERM=xterm-256color"
set "COLORTERM=truecolor"
set "DESK_TITLE=HydraDek"
set "WT=%LOCALAPPDATA%\Microsoft\WindowsApps\wt.exe"
if not "%~1"=="" goto here
if not exist "%WT%" goto here
"%~dp0hdek.exe" --prepare-terminal
if errorlevel 1 goto here
"%WT%" -w new --maximized new-tab --profile HydraDek-contrast --title "%DESK_TITLE%" --suppressApplicationTitle -d "%CD%\." "%~dp0hdek.exe" %*
if not errorlevel 1 exit /b 0
:here
title %DESK_TITLE%
"%~dp0hdek.exe" %*
if errorlevel 1 pause
