@echo off
rem Tra moi thu ve File Explorer nhu cu. Khong go QCfile, khong dong vao file nao khac.
reg delete "HKCU\Software\Classes\Directory\shell\open" /f >nul 2>nul
reg delete "HKCU\Software\Classes\Directory\shell" /ve /f >nul 2>nul
reg delete "HKCU\Software\Classes\Drive\shell\open" /f >nul 2>nul
reg delete "HKCU\Software\Classes\Drive\shell" /ve /f >nul 2>nul
reg delete "HKCU\Software\Classes\CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\shell\open" /f >nul 2>nul
reg delete "HKCU\Software\Classes\CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\shell" /ve /f >nul 2>nul
reg delete "HKCU\Software\Classes\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\shell\open" /f >nul 2>nul
reg delete "HKCU\Software\Classes\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\shell" /ve /f >nul 2>nul
reg delete "HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow" /f >nul 2>nul
echo.
echo Xong. Win+E, thu muc, This PC va Thung rac da mo bang File Explorer nhu cu.
if not "%1"=="/im" pause
exit /b 0
