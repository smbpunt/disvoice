@echo off
cd /d "%~dp0"
start /wait disvoice-t188.exe --proto-backdrop all --measure-out resultat.txt
echo Fini : resultat.txt
pause
