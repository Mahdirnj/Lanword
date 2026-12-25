@echo off
setlocal
set "LANWORD_TEST_EXE=%~dp0src-tauri\target\debug\Lanword.exe"
if not exist "%LANWORD_TEST_EXE%" (
    echo Lanword debug build was not found.
    pause
    exit /b 1
)
set "LANWORD_TEST_DATA=%LOCALAPPDATA%\com.mahdi-pc.lan-messenger\local-test"
set "WEBVIEW2_USER_DATA_FOLDER=%LANWORD_TEST_DATA%\Test A\webview"
start "Lanword - Test A" "%LANWORD_TEST_EXE%" --local-test-a
set "WEBVIEW2_USER_DATA_FOLDER=%LANWORD_TEST_DATA%\Test B\webview"
start "Lanword - Test B" "%LANWORD_TEST_EXE%" --local-test-b
