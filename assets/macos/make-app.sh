#!/bin/sh
# Makes ~/Applications/Phosphor.app, which opens the window version
# (`phosphor --gui`), so it can be kept in the Dock, found in Spotlight and
# Launchpad, and started with a click. Run it from a copy of Phosphor's
# source, after installing Phosphor with the window:
#
#     cargo install phosphor-studio --locked --features gui
#     sh assets/macos/make-app.sh
#
# The app holds no copy of Phosphor: it starts the installed program, so
# installing a newer Phosphor updates it too. Nothing outside
# ~/Applications is touched, and an app already there is replaced only if
# you say so.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
icon="$here/../icon/phosphor.icns"
apps="$HOME/Applications"
app="$apps/Phosphor.app"

# The program by its full path: an app opened from the Dock does not see the
# PATH a terminal has, where ~/.cargo/bin usually comes from.
phosphor=$(command -v phosphor || true)
if [ -z "$phosphor" ]; then
  echo "Phosphor isn't installed. Install it with the window first:"
  echo "    cargo install phosphor-studio --locked --features gui"
  exit 1
fi
version=$("$phosphor" --version | awk '{print $2}')

if [ -e "$app" ]; then
  printf 'Overwrite %s? y/n ' "$app"
  read -r answer
  case "$answer" in
    y | Y) ;;
    *) echo "Left it as it was."; exit 0 ;;
  esac
fi

# Built beside the old one and swapped in whole, so a failure part way
# leaves the old app as it was.
mkdir -p "$apps"
work=$(mktemp -d "$apps/.Phosphor.app.XXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/Contents/MacOS" "$work/Contents/Resources"
cp "$icon" "$work/Contents/Resources/phosphor.icns"

# `exec` so the app and Phosphor are one process: one icon in the Dock.
cat > "$work/Contents/MacOS/Phosphor" <<EOF
#!/bin/sh
cd "\$HOME"
exec "$phosphor" --gui "\$@"
EOF
chmod 755 "$work/Contents/MacOS/Phosphor"

cat > "$work/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Phosphor</string>
  <key>CFBundleDisplayName</key><string>Phosphor</string>
  <key>CFBundleIdentifier</key><string>io.github.joshjetson.phosphor</string>
  <key>CFBundleExecutable</key><string>Phosphor</string>
  <key>CFBundleIconFile</key><string>phosphor</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Phosphor records audio from your inputs.</string>
</dict>
</plist>
EOF

if [ -e "$app" ]; then
  old="$work.old"
  mv "$app" "$old"
  mv "$work" "$app"
  rm -rf "$old"
else
  mv "$work" "$app"
fi
trap - EXIT
echo "Made $app. Open it from Launchpad or Spotlight; to keep it in the Dock,"
echo "right-click its Dock icon while it runs and choose Options, Keep in Dock."
