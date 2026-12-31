# FrostMenu

A small frosted-glass desktop right-click menu for Windows 10/11. Rust, no external crates.

## Build (on Windows)
1. Install Rust from https://rustup.rs (accept the Visual Studio Build Tools it asks for).
2. In this folder run:  cargo build --release
3. Copy menu.ini next to target\release\frostmenu.exe
4. Run frostmenu.exe, then right-click empty space on the desktop or in a File Explorer folder.

## Use
- Shift + right-click, or "More options": the normal Windows menu.
- Right-clicking an icon keeps its normal menu.
- Esc or clicking elsewhere closes it.
- Quit: View > Quit FrostMenu.
- Start with Windows: press Win+R, type shell:startup, put a shortcut to frostmenu.exe there.
- Colours, blur and your own entries: edit menu.ini.

FrostMenu uses a mouse hook to catch the right-click, so antivirus software may ask about it.
Nothing is installed; quitting restores the normal menu.
