//! UI Automation measurements for v2 (FR-9.2, FR-9.3).
//!
//! Runs on the worker thread, COM in the multithreaded apartment. Every UI
//! Automation call is bounded by the 500 ms connection and transaction timeouts
//! of `IUIAutomation2`; a timeout is recorded, not retried.

use std::collections::HashSet;
use std::time::Instant;

use windows::core::Interface;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationTextPattern2, IUIAutomationTextRange, TextUnit_Line, UIA_TextPattern2Id,
    UIA_TextPatternId,
};

/// One measured call: time in microseconds and a result (`ok`, a value, or an error).
#[derive(Clone, Debug, Default)]
pub struct Step {
    pub us: u128,
    pub result: String,
}

#[derive(Clone, Debug, Default)]
pub struct Measurement {
    pub focused: Step,
    pub text_pattern: Step,
    pub selection: Step,
    pub selection_text: Step,
    pub caret_line: Step,
    pub uia_pid: u32,
    pub first_query: bool,
}

pub struct Probe {
    uia: Option<IUIAutomation>,
    init_error: String,
    seen: HashSet<u32>,
}

fn timed<T>(f: impl FnOnce() -> windows::core::Result<T>) -> (u128, windows::core::Result<T>) {
    let t = Instant::now();
    let r = f();
    (t.elapsed().as_micros(), r)
}

fn err(e: &windows::core::Error) -> String {
    // 0x80131505 is UIA_E_TIMEOUT.
    if e.code().0 as u32 == 0x8013_1505 {
        "timeout".into()
    } else {
        format!("error {:08X}", e.code().0 as u32)
    }
}

fn csv_safe(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c == '\r' || c == '\n' || c == ',' || c == '"' {
                ' '
            } else {
                c
            }
        })
        .collect()
}

impl Default for Probe {
    fn default() -> Self {
        Self::new()
    }
}

impl Probe {
    pub fn new() -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            match CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
            {
                Ok(uia) => {
                    if let Ok(u2) = uia.cast::<IUIAutomation2>() {
                        let _ = u2.SetConnectionTimeout(500);
                        let _ = u2.SetTransactionTimeout(500);
                    }
                    Probe {
                        uia: Some(uia),
                        init_error: String::new(),
                        seen: HashSet::new(),
                    }
                }
                Err(e) => Probe {
                    uia: None,
                    init_error: err(&e),
                    seen: HashSet::new(),
                },
            }
        }
    }

    /// Measure the focused element.
    pub fn measure(&mut self) -> Measurement {
        let mut m = Measurement::default();
        let Some(uia) = self.uia.clone() else {
            m.focused.result = format!("no UI Automation: {}", self.init_error);
            return m;
        };
        let (us, el) = timed(|| unsafe { uia.GetFocusedElement() });
        m.focused.us = us;
        let el: IUIAutomationElement = match el {
            Ok(e) => {
                m.focused.result = "ok".into();
                e
            }
            Err(e) => {
                m.focused.result = err(&e);
                return m;
            }
        };
        m.uia_pid = unsafe { el.CurrentProcessId() }.unwrap_or(0) as u32;
        m.first_query = self.seen.insert(m.uia_pid);

        let (us, tp) = timed(|| unsafe {
            el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        });
        m.text_pattern.us = us;
        let tp = match tp {
            Ok(tp) => {
                m.text_pattern.result = "ok".into();
                tp
            }
            Err(e) => {
                m.text_pattern.result = if e.code().is_ok() {
                    "none".into()
                } else {
                    err(&e)
                };
                return m;
            }
        };

        let (us, sel) = timed(|| unsafe { tp.GetSelection() });
        m.selection.us = us;
        let first: Option<IUIAutomationTextRange> = match sel {
            Ok(arr) => {
                let n = unsafe { arr.Length() }.unwrap_or(0);
                m.selection.result = format!("ranges={n}");
                if n > 0 {
                    unsafe { arr.GetElement(0) }.ok()
                } else {
                    None
                }
            }
            Err(e) => {
                m.selection.result = err(&e);
                None
            }
        };
        if let Some(r) = &first {
            let (us, t) = timed(|| unsafe { r.GetText(-1) });
            m.selection_text.us = us;
            m.selection_text.result = match t {
                Ok(b) => format!("len={}", b.len()),
                Err(e) => err(&e),
            };
        }

        // Caret line: TextPattern2::GetCaretRange, else the selection range expanded.
        let (us, line) = timed(|| unsafe {
            let range =
                match el.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) {
                    Ok(tp2) => {
                        let mut active = windows::core::BOOL(0);
                        tp2.GetCaretRange(&mut active)?
                    }
                    Err(_) => match &first {
                        Some(r) => r.Clone()?,
                        None => {
                            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                                0x80004005u32 as i32,
                            )))
                        }
                    },
                };
            range.ExpandToEnclosingUnit(TextUnit_Line)?;
            range.GetText(-1)
        });
        m.caret_line.us = us;
        m.caret_line.result = match line {
            Ok(b) => format!("len={}", b.len()),
            Err(e) => err(&e),
        };
        m
    }
}

impl Measurement {
    pub const CSV_HEADER: &'static str = "focused_us,focused,textpattern_us,textpattern,selection_us,selection,selection_text_us,selection_text,caret_line_us,caret_line,uia_pid,first_query";

    pub fn csv(&self) -> String {
        let s = |x: &Step| format!("{},{}", x.us, csv_safe(&x.result));
        format!(
            "{},{},{},{},{},{},{}",
            s(&self.focused),
            s(&self.text_pattern),
            s(&self.selection),
            s(&self.selection_text),
            s(&self.caret_line),
            self.uia_pid,
            self.first_query
        )
    }
}
