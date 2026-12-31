@echo off
rem Opens the Residue window. You can also drop an installer on this file. Changes no settings.
start "" "%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -STA -WindowStyle Hidden -File "%~dp0app.ps1" "%~1"
