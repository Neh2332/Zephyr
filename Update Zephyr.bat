@echo off
cd /d "%~dp0"
uv sync -q
.venv\Scripts\python.exe update.py %*
pause
