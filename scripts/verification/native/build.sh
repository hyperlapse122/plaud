#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../../.." && pwd)
bundle="$root/.verification/central.app/Contents"
mkdir -p "$bundle/MacOS"
cat > "$bundle/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.plaud.verification.central</string>
<key>CFBundleExecutable</key><string>central</string>
<key>CFBundleName</key><string>Plaud Verification</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSBluetoothAlwaysUsageDescription</key><string>Connect to your Plaud device for verification.</string>
</dict></plist>
PLIST
xcrun swiftc "$root/scripts/verification/native/central.swift" -o "$bundle/MacOS/central" -framework CoreBluetooth
ln -sf central.app/Contents/MacOS/central "$root/.verification/central"
