@echo off
title Panel Posting - mode dev
set "ROOT=%~dp0"
set "PANEL_DATA=%ROOT%data-dev"
set "WEBVIEW2_USER_DATA_FOLDER=%ROOT%data-dev\webview"
rem Studio dev memakai port sendiri, supaya bisa berjalan bersama panel asli.
set "PANEL_RUPA_PORT=3212"
set "CARGO_TARGET_DIR=%ROOT%dev\target"
cd /d "%ROOT%dev"
if not exist node_modules call npm install
node siapkan.cjs
if not exist "%ROOT%studio\node_modules" (
  cd /d "%ROOT%studio"
  call npm ci --omit=dev
)
cd /d "%ROOT%app"
call "%ROOT%dev\node_modules\.bin\tauri.cmd" dev --config "%ROOT%dev\tauri.dev.json"
if errorlevel 1 pause
