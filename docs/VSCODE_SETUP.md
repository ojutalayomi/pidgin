# VS Code/Cursor Setup for Pidgin

This guide helps you set up VS Code or Cursor for optimal Pidgin language development.

## Quick Setup

### 1. Install Basic Support

Run the installation script:

```bash
./scripts/install_vscode_support.sh
```

This automatically configures:
- File associations for `.pg` files
- Workspace settings
- Debug configurations
- Build tasks

### 2. Test the Setup

Create a test file:

```bash
echo 'printLn "Hello, Pidgin!";' > test.pg
```

Open `test.pg` in VS Code/Cursor - it should be recognized as a Pidgin file.

## Advanced Setup

### Full Language Extension

For enhanced features (syntax highlighting, snippets, auto-completion):

1. **Install Dependencies**:
   ```bash
   cd vscode-extension
   npm install
   ```

2. **Compile the Extension**:
   ```bash
   npm run compile
   ```

3. **Run in Development Mode**:
   - Open the `vscode-extension` folder in VS Code/Cursor
   - Press `F5` to launch the extension
   - Open a `.pg` file to see enhanced features

4. **Package the Extension** (Optional):
   ```bash
   npm install -g vsce
   vsce package
   ```

## Features Available

### Basic Support (After running install script)
- ✅ File association for `.pg` files
- ✅ Basic syntax highlighting
- ✅ Debug configurations
- ✅ Build tasks
- ✅ Auto-save and formatting

### Full Extension Features
- ✅ Enhanced syntax highlighting
- ✅ Code snippets (type `print`, `if`, `while`, etc.)
- ✅ Auto-completion for keywords and functions
- ✅ Hover information for built-in functions
- ✅ Symbol navigation (Go to Definition), including into standard library modules (needs `pidgin` v0.2.8+ on your PATH)
- ✅ Hover for functions, methods (with parameter names and return types) and classes
- ✅ Snippets for lambdas, `map`/`filter`, typed functions and test assertions
- ✅ Custom color theme

## Usage Examples

### Code Snippets
Type these prefixes and press Tab:

| Prefix | Result |
|--------|--------|
| `print` | `printLn "text";` |
| `if` | `if (condition) { ... }` |
| `while` | `while (condition) { ... }` |
| `function` | `function name(params) { ... }` |
| `let` | `let var = value;` |

### Debugging
1. Open a `.pg` file
2. Set breakpoints by clicking in the gutter
3. Press `F5` and select "Debug Pidgin File"
4. The debugger will stop at your breakpoints

### Build Tasks
- `Ctrl+Shift+P` → "Tasks: Run Task" → "build" (release build)
- `Ctrl+Shift+P` → "Tasks: Run Task" → "run-current-file" (run current file)

## Troubleshooting

### File Association Not Working
1. Check settings: `Ctrl+,` → search "files.associations"
2. Ensure `"*.pg": "plaintext"` is present
3. Restart VS Code/Cursor

### Syntax Highlighting Issues
1. Verify the extension is loaded (check Extensions panel)
2. Try manually setting language mode: `Ctrl+Shift+P` → "Change Language Mode" → "Plain Text"

### Extension Not Working
1. Check the Output panel for errors
2. Ensure TypeScript is compiled: `npm run compile`
3. Try reloading the window: `Ctrl+Shift+P` → "Developer: Reload Window"

## Customization

### Adding Custom Snippets
Edit `vscode-extension/snippets/pidgin.json`:

```json
{
    "Custom Snippet": {
        "prefix": "custom",
        "body": ["your", "code", "here"],
        "description": "Description"
    }
}
```

### Modifying Syntax Highlighting
Edit `vscode-extension/syntaxes/pidgin.tmLanguage.json` to change:
- Keyword colors
- Operator highlighting
- String formatting
- Comment styles

### Custom Color Theme
Edit `vscode-extension/themes/pidgin-color-theme.json` to customize colors.

## Integration with Pidgin Compiler

The setup includes integration with your Pidgin compiler:

- **Run Files**: `Ctrl+Shift+P` → "Tasks: Run Task" → "run-current-file"
- **Build Compiler**: `Ctrl+Shift+P` → "Tasks: Run Task" → "build"
- **Debug**: Set breakpoints and use the debug configurations

## Next Steps

1. **Explore the Language**: Try the test file in `vscode-extension/test.pg`
2. **Customize**: Modify snippets and syntax highlighting to your preferences
3. **Contribute**: Add new features to the extension
4. **Share**: Package and share the extension with others

## Support

For issues or questions:
1. Check the troubleshooting section above
2. Review the extension logs in the Output panel
3. Check the VS Code/Cursor documentation
4. Open an issue in the project repository
