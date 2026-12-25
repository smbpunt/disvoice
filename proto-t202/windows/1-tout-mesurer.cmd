@echo off
chcp 65001 >nul
cd /d "%~dp0"
if not defined T202_SECONDS set T202_SECONDS=25
echo.
echo  Disvoice, prototype T202 : 12 a 15 minutes.
echo  Suivez les consignes dans les fenetres qui s'ouvrent.
echo  Laissez cette fenetre noire ouverte jusqu'a "TERMINE".
echo.
start /wait "" programmes\proto-t202.exe --guide %T202_ARGS%
if errorlevel 1 echo Le programme s'est arrete avec une erreur. >> resultat.txt
findstr /C:"ABSENT" resultat.txt >nul && goto fin
echo.
echo  Derniere partie, 2 minutes : des images de test. Ne touchez a rien.
echo. >> resultat.txt
echo == 7. Rendu des videos de la V1.12, avec et sans la variable >> resultat.txt
for %%m in (sans avec avec sans) do call :rendu %%m
:fin
echo.
echo  TERMINE. Renvoyez resultat.txt et le dossier journaux.
pause
exit /b

:rendu
if "%1"=="avec" (set GPUI_DISABLE_DIRECT_COMPOSITION=1) else (set GPUI_DISABLE_DIRECT_COMPOSITION=)
echo ---- %1 GPUI_DISABLE_DIRECT_COMPOSITION >> resultat.txt
programmes\display.exe --seconds %T202_SECONDS% >> resultat.txt 2>&1
exit /b
