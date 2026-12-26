@echo off
rem SPDX-License-Identifier: GPL-3.0-only
setlocal
title Asmoretto - Port to APK
rem Usage: drag the game folder onto this file, or double-click it and enter the path.
set "PY=%~dp0runtime\python\python.exe"
if exist "%PY%" goto run
rem no bundled Python: use the installed one, and download the required packages once
py -3.12 -c "" 2>nul
if errorlevel 1 (
  echo Python 3.12 is needed. Get it from https://www.python.org/downloads/ and start this again.
  goto end
)
if not exist "%~dp0tools\pylib\PIL" (
  echo Getting the helpers, once...
  py -3.12 -m pip install --quiet --disable-pip-version-check --target "%~dp0tools\pylib" -r "%~dp0requirements.txt"
  if errorlevel 1 (
    echo The helpers could not be downloaded.
    goto end
  )
)
py -3.12 -X utf8 -I "%~dp0port_to_apk.py" %*
goto end
:run
"%PY%" -X utf8 -I "%~dp0port_to_apk.py" %*
:end
echo.
if not defined PORT_NO_PAUSE pause
