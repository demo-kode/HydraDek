@echo off
setlocal
set "EXE=%~dp0hdek.exe"
if not exist "%EXE%" if defined CARGO_TARGET_DIR set "EXE=%CARGO_TARGET_DIR%\release\hdek.exe"
if not exist "%EXE%" set "EXE=%~dp0target\release\hdek.exe"
if not exist "%EXE%" (
    echo Install HydraDek with the MSI or build hdek.exe first.
    exit /b 1
)
if /i "%~1"=="--check" goto check
if not "%~1"=="" (
    echo Usage: install.cmd [--check]
    exit /b 1
)
echo Configuring Windows Terminal for this user. Ctrl+V and Alt+Enter will pass through
echo to applications in all profiles of Windows Terminal. Settings are backed up before changes.
"%EXE%" --setup-terminal
set "RC=%errorlevel%"
if not "%RC%"=="0" echo Setup failed. Check the message above and run install.cmd again.
exit /b %RC%
:check
"%EXE%" --check-terminal
exit /b %errorlevel%
