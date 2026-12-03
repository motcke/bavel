//! `bavel --dump-map` (SPEC 4.1 step 8).

use bavel_core::{Direction, SCAN_VKS};
use bavel_win::layout_pair::{self, is_english};
use bavel_win::layouts;

use crate::config;
use crate::console;

fn show(c: Option<char>) -> String {
    match c {
        None => "·".into(),
        Some(' ') => "space".into(),
        Some(c) => c.to_string(),
    }
}

pub fn run() -> i32 {
    console::attach();
    let settings = config::load_existing(&config::config_path()).unwrap_or_default();
    let installed = layouts::installed();
    let mut out = String::new();
    out.push_str("Installed layouts:\n");
    for &h in &installed {
        out.push_str(&format!(
            "  {:08X}  {:<6} {}\n",
            h as u32,
            layouts::locale_name(h),
            if is_english(h) { "(English)" } else { "" }
        ));
    }
    let pair = match layout_pair::choose(&installed, settings.primary(), settings.secondary()) {
        Ok(p) => p,
        Err(e) => {
            out.push_str(&format!(
                "\nNo pair: {e:?}. Install an English layout and one other layout.\n"
            ));
            console::print(&out);
            return 1;
        }
    };
    let (p, s) = (pair.primary, pair.secondary);
    out.push_str(&format!(
        "\nPair: primary {:08X} ({}), secondary {:08X} ({})\n\n",
        p as u32,
        layouts::locale_name(p),
        s as u32,
        layouts::locale_name(s)
    ));
    let pt = layouts::key_table(p);
    let st = layouts::key_table(s);
    out.push_str("Key   | primary | +Shift | secondary | +Shift\n");
    out.push_str("------|---------|--------|-----------|-------\n");
    for (i, vk) in SCAN_VKS.iter().enumerate() {
        out.push_str(&format!(
            "0x{vk:02X}  | {:<7} | {:<6} | {:<9} | {}\n",
            show(pt[i].unshifted),
            show(pt[i].shifted),
            show(st[i].unshifted),
            show(st[i].shifted)
        ));
    }
    let map = layouts::build_map(p, s);
    for (title, dir) in [
        ("Primary to secondary", Direction::PrimaryToSecondary),
        ("Secondary to primary", Direction::SecondaryToPrimary),
    ] {
        out.push_str(&format!("\n{title}:\n"));
        let line: Vec<String> = map
            .entries(dir)
            .iter()
            .map(|(a, b)| format!("{a}→{b}"))
            .collect();
        for chunk in line.chunks(12) {
            out.push_str("  ");
            out.push_str(&chunk.join("  "));
            out.push('\n');
        }
    }
    console::print(&out);
    0
}
