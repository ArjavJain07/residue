@echo off
rem Runs residue.ps1 with the PowerShell that comes with Windows. Changes no settings.
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "%~dp0residue.ps1" %*
