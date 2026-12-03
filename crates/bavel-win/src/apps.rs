//! Application profiles by process name (SPEC 5.5, FR-4, FR-8.1).

/// How Bavel treats the focused application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// Ctrl+C, Home + Shift+End, Ctrl+V.
    Default,
    /// Word: Home, Shift+End, then one step back over the paragraph mark (FR-4.2).
    Word,
    /// Acrobat and Reader: Ctrl+A when nothing is selected (FR-4.3).
    Acrobat,
    /// Excel: commit the cell, copy the whole cell, paste the result into it (SPEC 5.5, D43).
    Excel,
    /// Terminals: Bavel sends nothing and leaves the clipboard alone (FR-8.1).
    Terminal,
}

const TERMINAL_IMAGES: &[&str] = &[
    "windowsterminal.exe",
    "conhost.exe",
    "openconsole.exe",
    "mintty.exe",
];
const TERMINAL_CLASSES: &[&str] = &["CASCADIA_HOSTING_WINDOW_CLASS", "ConsoleWindowClass"];

/// Pick the profile from the image file name (no path) and the window classes
/// of the foreground and focused windows. Matching by process name, not window
/// title (FR-4.5).
/// Office programs that read the clipboard more than once around a paste; Bavel
/// waits longer before restoring it (D45).
pub fn slow_paste(image: &str) -> bool {
    matches!(
        image.to_ascii_lowercase().as_str(),
        "winword.exe" | "excel.exe" | "outlook.exe" | "powerpnt.exe" | "onenote.exe"
    )
}

pub fn profile_for(image: &str, fg_class: &str, focus_class: &str) -> Profile {
    let image = image.to_ascii_lowercase();
    if TERMINAL_IMAGES.contains(&image.as_str())
        || TERMINAL_CLASSES.contains(&fg_class)
        || TERMINAL_CLASSES.contains(&focus_class)
    {
        return Profile::Terminal;
    }
    match image.as_str() {
        "winword.exe" => Profile::Word,
        "acrobat.exe" | "acrord32.exe" => Profile::Acrobat,
        "excel.exe" => Profile::Excel,
        _ => Profile::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table() {
        assert_eq!(profile_for("WINWORD.EXE", "OpusApp", "_WwG"), Profile::Word);
        assert_eq!(profile_for("AcroRd32.exe", "", ""), Profile::Acrobat);
        assert_eq!(profile_for("Acrobat.exe", "", ""), Profile::Acrobat);
        assert_eq!(
            profile_for("WindowsTerminal.exe", "", ""),
            Profile::Terminal
        );
        assert_eq!(
            profile_for("cmd.exe", "ConsoleWindowClass", ""),
            Profile::Terminal
        );
        assert_eq!(
            profile_for("x.exe", "CASCADIA_HOSTING_WINDOW_CLASS", ""),
            Profile::Terminal
        );
        assert_eq!(profile_for("mintty.exe", "", ""), Profile::Terminal);
        assert_eq!(profile_for("OpenConsole.exe", "", ""), Profile::Terminal);
        assert_eq!(profile_for("EXCEL.EXE", "XLMAIN", "EXCEL6"), Profile::Excel);
        assert_eq!(
            profile_for("notepad.exe", "Notepad", "RichEditD2DPT"),
            Profile::Default
        );
    }
}
