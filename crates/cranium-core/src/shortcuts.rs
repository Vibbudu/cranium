use crate::models::ShortcutBinding;

pub fn default_shortcuts() -> Vec<ShortcutBinding> {
    let rows = [
        ("new-tab", "New Tab / Command Bar", "Ctrl+T", "Tabs"),
        ("focus-omnibox", "Edit URL / Focus Address Bar", "Ctrl+L", "Navigation"),
        ("command-palette", "Command Palette", "Ctrl+K", "Tools"),
        ("close-tab", "Close Current Tab", "Ctrl+W", "Tabs"),
        ("reopen-tab", "Reopen Closed Tab", "Ctrl+Shift+T", "Tabs"),
        ("pin-tab", "Pin / Unpin Tab", "Ctrl+D", "Tabs"),
        ("toggle-sidebar", "Show / Hide Sidebar", "Ctrl+S", "Window"),
        ("find-in-page", "Find in Page", "Ctrl+F", "Tools"),
        ("reload", "Reload Page", "Ctrl+R", "Navigation"),
        ("hard-reload", "Hard Reload Page", "Ctrl+Shift+R", "Navigation"),
        ("back", "Navigate Back", "Alt+Left", "Navigation"),
        ("forward", "Navigate Forward", "Alt+Right", "Navigation"),
        ("copy-url", "Copy Current URL", "Ctrl+Shift+C", "Navigation"),
        ("next-tab", "Switch to Next Tab", "Ctrl+Tab", "Tabs"),
        ("split-view", "Toggle Split View", "Ctrl+Shift+\\", "Window"),
        ("history", "History", "Ctrl+H", "Tools"),
        ("downloads", "Downloads", "Ctrl+J", "Tools"),
        ("settings", "Settings", "Ctrl+,", "Tools"),
        ("devtools", "Developer Tools", "F12", "Tools"),
        ("print", "Print Page", "Ctrl+P", "Navigation"),
        ("view-source", "View Page Source", "Ctrl+U", "Tools"),
        ("private-mode", "Toggle Private Browsing", "Ctrl+Shift+N", "Window"),
    ];
    rows.into_iter()
        .map(|(id, label, acc, cat)| ShortcutBinding {
            id: id.to_string(),
            label: label.to_string(),
            accelerator: acc.to_string(),
            category: cat.to_string(),
        })
        .collect()
}
