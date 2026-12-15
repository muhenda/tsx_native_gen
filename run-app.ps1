$root = "D:\AndroidToolchain"
$sdk = "$root\android-sdk"
$env:ANDROID_HOME = $sdk
$env:ANDROID_SDK_ROOT = $sdk
$adb = (Get-ChildItem $root -Recurse -Filter adb.exe -ErrorAction SilentlyContinue | Select-Object -First 1).FullName
$avd = "tsx_ultra_light_34"

# Find where the virtual device is stored
$ini = Get-ChildItem $root, "$HOME\.android" -Recurse -Filter "$avd.ini" -ErrorAction SilentlyContinue | Select-Object -First 1
if ($ini) { $env:ANDROID_AVD_HOME = $ini.DirectoryName }

if (-not ((& $adb devices) -match '^emulator-\d+')) {
    Start-Process "$sdk\emulator\emulator.exe" -ArgumentList "-avd $avd -memory 1024 -no-boot-anim"
}

Write-Host "Waiting for the emulator to boot..."
while ("$(& $adb -e shell getprop sys.boot_completed 2>$null)".Trim() -ne "1") { Start-Sleep 5 }

& $adb -e install -r "out\tsx\dist\app-debug.apk"
$line = Select-String -Path out\tsx\app\build.gradle.kts -Pattern 'applicationId = "([^"]+)"'
& $adb -e shell monkey -p $line.Matches[0].Groups[1].Value -c android.intent.category.LAUNCHER 1
