//! Writing a shortcut ("Super+Ctrl+W" in the settings) the way the system writes it.

/// "Win+Ctrl+W" on Windows, "⌃⌘W" on a Mac.
pub fn shown(shortcut: &str) -> String {
    if cfg!(target_os = "macos") {
        on_a_mac(shortcut)
    } else {
        shortcut.replace("Super", "Win")
    }
}

/// Apple's symbols, in Apple's order.
fn on_a_mac(shortcut: &str) -> String {
    let mut symbols = Vec::new();
    let mut key = String::new();
    for part in shortcut.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => symbols.push((0, '⌃')),
            "alt" | "option" => symbols.push((1, '⌥')),
            "shift" => symbols.push((2, '⇧')),
            "super" | "cmd" | "command" | "cmdorctrl" | "commandorcontrol" => {
                symbols.push((3, '⌘'));
            }
            _ => key = part.to_string(),
        }
    }
    symbols.sort_unstable();
    symbols.into_iter().map(|(_, s)| s).collect::<String>() + &key
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_shows_symbols_in_its_own_order() {
        assert_eq!(on_a_mac("Super+Ctrl+W"), "⌃⌘W");
        assert_eq!(on_a_mac("CmdOrCtrl+Shift+Alt+F5"), "⌥⇧⌘F5");
    }
}
