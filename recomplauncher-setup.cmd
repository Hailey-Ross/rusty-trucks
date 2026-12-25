@echo off
rem Setup step for RecompLauncher (recomplauncher.json "prepare"): converts your Skate 3 disc into data\ without a window.
rem Usage: recomplauncher-setup.cmd --source=<Skate 3 ISO, default.xex or game folder>
"%~dp0support\skate3setup.exe" --task tools/recomplauncher_prepare.py --base "%~dp0data" --game-exe "%~dp0skate3rust.exe" %*
exit /b %ERRORLEVEL%
