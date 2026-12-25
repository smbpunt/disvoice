@echo off
chcp 65001 >nul
cd /d "%~dp0"
echo.
echo  Facultatif, 8 minutes : le vrai client avec une video de test.
echo  Ne touchez a rien jusqu'a "TERMINE".
echo.
set GPUI_DISABLE_DIRECT_COMPOSITION=
start /wait "" programmes\disvoice-t188.exe --proto-backdrop video --measure-out client-sans.txt
set GPUI_DISABLE_DIRECT_COMPOSITION=1
start /wait "" programmes\disvoice-t188.exe --proto-backdrop video --measure-out client-avec.txt
echo  TERMINE. Renvoyez client-sans.txt et client-avec.txt.
pause
