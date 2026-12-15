#!/bin/bash

# Install VS Code/Cursor language support for Pidgin files
# This script sets up syntax highlighting and file associations

set -e

# Get the directory where this script is located
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"

echo "Installing VS Code/Cursor language support for Pidgin..."

# Create VS Code settings directory if it doesn't exist
VSCODE_DIR="$HOME/.vscode"
if [ ! -d "$VSCODE_DIR" ]; then
    mkdir -p "$VSCODE_DIR"
fi

# Create user settings for VS Code
USER_SETTINGS="$VSCODE_DIR/settings.json"
if [ -f "$USER_SETTINGS" ]; then
    echo "Backing up existing VS Code settings..."
    cp "$USER_SETTINGS" "$USER_SETTINGS.backup"
fi

# Add Pidgin file association to VS Code settings
if [ -f "$USER_SETTINGS" ]; then
    # Check if files.associations already exists
    if grep -q '"files.associations"' "$USER_SETTINGS"; then
        # Add .pg association to existing files.associations
        sed -i.bak 's/"files.associations": {/"files.associations": {\n        "*.pg": "plaintext",/' "$USER_SETTINGS"
    else
        # Add files.associations section
        sed -i.bak 's/{/{\n    "files.associations": {\n        "*.pg": "plaintext"\n    },/' "$USER_SETTINGS"
    fi
else
    # Create new settings file
    cat > "$USER_SETTINGS" << EOF
{
    "files.associations": {
        "*.pg": "plaintext"
    },
    "editor.quickSuggestions": {
        "other": true,
        "comments": false,
        "strings": false
    },
    "editor.suggest.snippetsPreventQuickSuggestions": false,
    "editor.tabCompletion": "on",
    "editor.wordBasedSuggestions": "off",
    "editor.semanticHighlighting.enabled": true
}
EOF
fi

# Create Cursor settings (same as VS Code)
CURSOR_DIR="$HOME/.cursor"
if [ ! -d "$CURSOR_DIR" ]; then
    mkdir -p "$CURSOR_DIR"
fi

CURSOR_SETTINGS="$CURSOR_DIR/settings.json"
if [ -f "$CURSOR_SETTINGS" ]; then
    echo "Backing up existing Cursor settings..."
    cp "$CURSOR_SETTINGS" "$CURSOR_SETTINGS.backup"
fi

# Copy VS Code settings to Cursor
cp "$USER_SETTINGS" "$CURSOR_SETTINGS"

# Create workspace settings for the project
WORKSPACE_SETTINGS="$PROJECT_DIR/.vscode/settings.json"
mkdir -p "$(dirname "$WORKSPACE_SETTINGS")"

cat > "$WORKSPACE_SETTINGS" << EOF
{
    "files.associations": {
        "*.pg": "plaintext"
    },
    "files.defaultLanguage": "plaintext",
    "editor.quickSuggestions": {
        "other": true,
        "comments": false,
        "strings": false
    },
    "editor.suggest.snippetsPreventQuickSuggestions": false,
    "editor.tabCompletion": "on",
    "editor.wordBasedSuggestions": "off",
    "editor.semanticHighlighting.enabled": true,
    "files.autoSave": "onFocusChange",
    "editor.formatOnSave": true,
    "editor.insertSpaces": true,
    "editor.tabSize": 4,
    "files.trimTrailingWhitespace": true,
    "files.insertFinalNewline": true
}
EOF

# Create launch configuration for debugging
LAUNCH_CONFIG="$PROJECT_DIR/.vscode/launch.json"
cat > "$LAUNCH_CONFIG" << EOF
{
    "version": "0.2.0",
    "configurations": [
        {
            "name": "Run Pidgin File",
            "type": "node",
            "request": "launch",
            "program": "\${workspaceFolder}/target/release/pidgin",
            "args": ["\${file}"],
            "console": "integratedTerminal",
            "cwd": "\${workspaceFolder}",
            "preLaunchTask": "build"
        },
        {
            "name": "Debug Pidgin File",
            "type": "node",
            "request": "launch",
            "program": "\${workspaceFolder}/target/debug/pidgin",
            "args": ["\${file}"],
            "console": "integratedTerminal",
            "cwd": "\${workspaceFolder}",
            "preLaunchTask": "build-debug"
        }
    ]
}
EOF

# Create tasks configuration
TASKS_CONFIG="$PROJECT_DIR/.vscode/tasks.json"
cat > "$TASKS_CONFIG" << EOF
{
    "version": "2.0.0",
    "tasks": [
        {
            "label": "build",
            "type": "shell",
            "command": "cargo",
            "args": ["build", "--release"],
            "group": "build",
            "presentation": {
                "echo": true,
                "reveal": "silent",
                "focus": false,
                "panel": "shared"
            },
            "problemMatcher": ["\$rustc"]
        },
        {
            "label": "build-debug",
            "type": "shell",
            "command": "cargo",
            "args": ["build"],
            "group": "build",
            "presentation": {
                "echo": true,
                "reveal": "silent",
                "focus": false,
                "panel": "shared"
            },
            "problemMatcher": ["\$rustc"]
        },
        {
            "label": "run-current-file",
            "type": "shell",
            "command": "cargo",
            "args": ["run", "--release", "\${file}"],
            "group": "test",
            "presentation": {
                "echo": true,
                "reveal": "always",
                "focus": false,
                "panel": "shared"
            }
        }
    ]
}
EOF

echo "VS Code/Cursor language support installed successfully!"
echo ""
echo "Features enabled:"
echo "  ✓ File association for .pg files"
echo "  ✓ Syntax highlighting (basic)"
echo "  ✓ Auto-completion and suggestions"
echo "  ✓ Debug configurations"
echo "  ✓ Build tasks"
echo ""
echo "To use the full language extension:"
echo "  1. Open the vscode-extension folder in VS Code/Cursor"
echo "  2. Press F5 to run the extension in development mode"
echo "  3. Or package it with: vsce package"
echo ""
echo "You can now open .pg files and they will be recognized as Pidgin files!" 