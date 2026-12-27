@echo off
cd /d "%~dp0"
if not exist ".venv" uv sync
powershell -NoProfile -WindowStyle Hidden -Command "Start-Process .venv\Scripts\python.exe zephyr\launch.py -WindowStyle Hidden"
