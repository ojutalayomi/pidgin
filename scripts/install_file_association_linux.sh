#!/bin/bash

# Install file association for .pg files on Linux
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

# Create desktop entry
DESKTOP_ENTRY="$HOME/.local/share/applications/pidgin-compiler.desktop"
mkdir -p "$(dirname "$DESKTOP_ENTRY")"

cat > "$DESKTOP_ENTRY" << EOF
[Desktop Entry]
Version=1.0
Type=Application
Name=Pidgin Compiler
Comment=Compile and run Pidgin source files
Exec=$BINARY_PATH %f
Terminal=true
MimeType=text/x-pidgin;
Categories=Development;
EOF

# Make desktop entry executable
chmod +x "$DESKTOP_ENTRY"

# Create MIME type
MIME_DIR="$HOME/.local/share/mime"
MIME_PACKAGES_DIR="$MIME_DIR/packages"
mkdir -p "$MIME_PACKAGES_DIR"

cat > "$MIME_PACKAGES_DIR/pidgin.xml" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="text/x-pidgin">
    <comment>Pidgin source file</comment>
    <glob pattern="*.pg"/>
    <magic priority="50">
      <match type="string" value="printLn" offset="0"/>
    </magic>
  </mime-type>
</mime-info>
EOF

# Update MIME database
echo "Updating MIME database..."
update-mime-database "$MIME_DIR"

# Update desktop database
echo "Updating desktop database..."
update-desktop-database "$HOME/.local/share/applications"

echo "File association installed successfully!"
echo "You can now double-click .pg files to open them with the Pidgin compiler."
echo ""
echo "To test, try:"
echo "  echo 'printLn \"Hello, World!\";' > test.pg"
echo "  xdg-open test.pg" 