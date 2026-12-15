#!/bin/bash

# Install file association for .pg files on macOS
# This script registers .pg files to open with the Pidgin compiler

set -e

# Get the directory where this script is located
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"

# Build the project if not already built
echo "Building Pidgin compiler..."
cd "$PROJECT_DIR"
cargo build --release

# Get the path to the compiled binary
BINARY_PATH="$PROJECT_DIR/target/release/pidgin"

# Check if binary exists
if [ ! -f "$BINARY_PATH" ]; then
    echo "Error: Binary not found at $BINARY_PATH"
    echo "Please run 'cargo build --release' first"
    exit 1
fi

echo "Installing file association for .pg files..."

# Create a temporary .app bundle structure
TEMP_DIR=$(mktemp -d)
APP_NAME="PidginCompiler"
APP_PATH="$TEMP_DIR/$APP_NAME.app"
CONTENTS_PATH="$APP_PATH/Contents"
MACOS_PATH="$CONTENTS_PATH/MacOS"
INFO_PLIST="$CONTENTS_PATH/Info.plist"

# Create directory structure
mkdir -p "$MACOS_PATH"

# Copy the binary
cp "$BINARY_PATH" "$MACOS_PATH/$APP_NAME"

# Make it executable
chmod +x "$MACOS_PATH/$APP_NAME"

# Create Info.plist
cat > "$INFO_PLIST" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>$APP_NAME</string>
    <key>CFBundleIdentifier</key>
    <string>com.pidgin.compiler</string>
    <key>CFBundleName</key>
    <string>Pidgin Compiler</string>
    <key>CFBundleVersion</key>
    <string>1.0</string>
    <key>CFBundleDocumentTypes</key>
    <array>
        <dict>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>pg</string>
            </array>
            <key>CFBundleTypeName</key>
            <string>Pidgin Source File</string>
            <key>CFBundleTypeRole</key>
            <string>Editor</string>
            <key>LSHandlerRank</key>
            <string>Owner</string>
        </dict>
    </array>
</dict>
</plist>
EOF

# Install the app bundle
INSTALL_PATH="/Applications/$APP_NAME.app"
if [ -d "$INSTALL_PATH" ]; then
    echo "Removing existing installation..."
    rm -rf "$INSTALL_PATH"
fi

echo "Installing to $INSTALL_PATH..."
cp -R "$APP_PATH" "/Applications/"

# Register with Launch Services
echo "Registering with Launch Services..."
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "/Applications/$APP_NAME.app"

# Clean up
rm -rf "$TEMP_DIR"

echo "File association installed successfully!"
echo "You can now double-click .pg files to open them with the Pidgin compiler."
echo ""
echo "To test, try:"
echo "  echo 'printLn \"Hello, World!\";' > test.pg"
echo "  open test.pg" 