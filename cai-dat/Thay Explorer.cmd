@echo off
rem Win+E, thu muc, o dia, This PC, Thung rac va nut "Hien trong thu muc" cua app khac mo bang QCfile.
rem Chi ghi cai dat cua nguoi dung nay, khong can quyen quan tri. Go bang "Tra ve Explorer.cmd".
set LOI=1
set "QC=%~dp0qcfile.exe"
if not exist "%QC%" echo Khong thay qcfile.exe canh file nay.& goto het
set LOI=
reg add "HKCU\Software\Classes\Directory\shell" /ve /d open /f >nul || set LOI=1
reg add "HKCU\Software\Classes\Directory\shell\open\command" /ve /d "\"%QC%\" --mo \"%%1\"" /f >nul || set LOI=1
reg add "HKCU\Software\Classes\Drive\shell" /ve /d open /f >nul || set LOI=1
reg add "HKCU\Software\Classes\Drive\shell\open\command" /ve /d "\"%QC%\" --mo \"%%1\"" /f >nul || set LOI=1
reg add "HKCU\Software\Classes\CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\shell" /ve /d open /f >nul || set LOI=1
reg add "HKCU\Software\Classes\CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\shell\open\command" /ve /d "\"%QC%\" --mo \"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\"" /f >nul || set LOI=1
reg add "HKCU\Software\Classes\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\shell" /ve /d open /f >nul || set LOI=1
reg add "HKCU\Software\Classes\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\shell\open\command" /ve /d "\"%QC%\" --mo \"::{645FF040-5081-101B-9F08-00AA002F954E}\"" /f >nul || set LOI=1
reg add "HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command" /ve /d "\"%QC%\"" /f >nul || set LOI=1
reg add "HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command" /v DelegateExecute /d "" /f >nul || set LOI=1
echo.
if defined LOI (echo Co muc khong ghi duoc.) else echo Xong. Thu muc, This PC va Thung rac gio mo bang QCfile.
:het
if not "%1"=="/im" pause
if defined LOI exit /b 1
