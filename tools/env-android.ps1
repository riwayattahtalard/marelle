# Build environment for the Android app (`android/`). Dot-source it: `. tools/env-android.ps1`
#
# Needs a JDK 21 in %LOCALAPPDATA%\Android\jdk-21 and the Android SDK in %LOCALAPPDATA%\Android\Sdk.
$android = Join-Path $env:LOCALAPPDATA "Android"
$env:JAVA_HOME = Join-Path $android "jdk-21"
$env:ANDROID_HOME = Join-Path $android "Sdk"
$adb = Join-Path $env:ANDROID_HOME "platform-tools"
if (-not ($env:PATH -split ";" | Where-Object { $_ -eq $adb })) { $env:PATH = "$adb;$env:PATH" }
