@echo off
setlocal

REM Build the Windows app and installer. Run from the repo root with the venv activated:
REM   build.bat [version]        e.g. build.bat 1.0.0
REM Output: dist\CVBuilder\CVBuilder.exe and, if Inno Setup is installed,
REM dist\CVBuilder-Setup-<version>.exe

set "CVB_VERSION=%~1"
if "%CVB_VERSION%"=="" set "CVB_VERSION=0.0.0"

where pyinstaller >nul 2>&1
if errorlevel 1 (
    echo pyinstaller not found. Activate your venv and run: pip install -r requirements-build.txt
    exit /b 1
)

python scripts\fetch_tectonic.py
if errorlevel 1 (
    echo Could not fetch the Tectonic LaTeX engine.
    exit /b 1
)

if exist build rmdir /s /q build
if exist dist rmdir /s /q dist

pyinstaller --noconfirm app.spec
if errorlevel 1 (
    echo Build failed.
    exit /b 1
)
echo.
echo App built: dist\CVBuilder\CVBuilder.exe

set "ISCC="
where iscc >nul 2>&1 && set "ISCC=iscc"
if not defined ISCC if exist "%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe" set "ISCC=%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"
if not defined ISCC if exist "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if not defined ISCC if exist "%ProgramFiles%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles%\Inno Setup 6\ISCC.exe"
if not defined ISCC (
    echo Inno Setup not found, so no installer was made. Install it with:
    echo   winget install JRSoftware.InnoSetup
    exit /b 0
)

"%ISCC%" /Q /DMyAppVersion=%CVB_VERSION% installer\windows\CVBuilder.iss
if errorlevel 1 (
    echo Installer build failed.
    exit /b 1
)
echo Installer built: dist\CVBuilder-Setup-%CVB_VERSION%.exe
endlocal
