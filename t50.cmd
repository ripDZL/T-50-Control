@echo off
rem T-50 Control launcher. Builds when sources changed, then:
rem   .\t50            opens the app (GUI)
rem   .\t50 dump       runs the command-line tool (any arguments)
setlocal
where cargo >nul 2>nul || set "PATH=%PATH%;%USERPROFILE%\.cargo\bin"
where cargo >nul 2>nul || (echo cargo not found. Install Rust: winget install Rustlang.Rustup & exit /b 1)
pushd "%~dp0"
cargo build --release -q || (popd & exit /b 1)
popd
if "%~1"=="" (
    start "" "%~dp0target\release\t50-control.exe"
    exit /b 0
)
"%~dp0target\release\t50-cli.exe" %*
