@echo off
REM Install file association for .pg files on Windows
REM This script registers .pg files to open with the Pidgin compiler

setlocal enabledelayedexpansion

REM Get the directory where this script is located
set "SCRIPT_DIR=%~dp0"
set "PROJECT_DIR=%SCRIPT_DIR%.."

REM Build the project if not already built
echo Building Pidgin compiler...
cd /d "%PROJECT_DIR%"
cargo build --release

REM Get the path to the compiled binary
set "BINARY_PATH=%PROJECT_DIR%\target\release\pidgin.exe"

REM Check if binary exists
if not exist "%BINARY_PATH%" (
    echo Error: Binary not found at %BINARY_PATH%
    echo Please run 'cargo build --release' first
    exit /b 1
)

echo Installing file association for .pg files...

REM Create registry entries for file association
echo Creating registry entries...

REM Register the file extension
reg add "HKEY_CLASSES_ROOT\.pg" /ve /d "PidginSourceFile" /f

REM Register the file type
reg add "HKEY_CLASSES_ROOT\PidginSourceFile" /ve /d "Pidgin Source File" /f
reg add "HKEY_CLASSES_ROOT\PidginSourceFile\DefaultIcon" /ve /d "%BINARY_PATH%,0" /f

REM Register the open command
reg add "HKEY_CLASSES_ROOT\PidginSourceFile\shell\open\command" /ve /d "\"%BINARY_PATH%\" \"%%1\"" /f

REM Register the compile command
reg add "HKEY_CLASSES_ROOT\PidginSourceFile\shell\compile\command" /ve /d "\"%BINARY_PATH%\" \"%%1\"" /f
reg add "HKEY_CLASSES_ROOT\PidginSourceFile\shell\compile" /ve /d "Compile with Pidgin" /f

REM Add to "Open with" menu
reg add "HKEY_CURRENT_USER\Software\Classes\Applications\pidgin.exe\shell\open\command" /ve /d "\"%BINARY_PATH%\" \"%%1\"" /f

echo File association installed successfully!
echo You can now double-click .pg files to open them with the Pidgin compiler.
echo.
echo To test, try:
echo   echo printLn "Hello, World!"; > test.pg
echo   start test.pg 