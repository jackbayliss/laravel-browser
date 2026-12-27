//! What can be changed about the browser, such as where it is and what it says it is.

/// A phone or tablet to show the page as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    IPhoneSE,
    IPhone15,
    Pixel8,
    IPadPro,
}

const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";
const IPAD: &str = "Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";
const PIXEL: &str =
    "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36";

impl Device {
    /// The device's width, height, pixel density, and user agent.
    pub(crate) fn screen(self) -> (u32, u32, f64, &'static str) {
        match self {
            Self::IPhoneSE => (375, 667, 2.0, IPHONE),
            Self::IPhone15 => (393, 852, 3.0, IPHONE),
            Self::Pixel8 => (412, 915, 2.625, PIXEL),
            Self::IPadPro => (1024, 1366, 2.0, IPAD),
        }
    }
}

/// What's been changed about the browser that later changes need to know.
#[derive(Debug, Default)]
pub(crate) struct Emulated {
    pub(crate) user_agent: Option<String>,
    pub(crate) locale: Option<String>,
    /// The keys being held, as Chrome counts them.
    pub(crate) modifiers: u32,
}

/// A key that can be held: its bit among the modifiers, its code, and its name.
pub(crate) fn modifier(name: &str) -> Option<(u32, u32, &'static str)> {
    match name {
        "alt" => Some((1, 18, "Alt")),
        "control" => Some((2, 17, "Control")),
        "meta" => Some((4, 91, "Meta")),
        "shift" => Some((8, 16, "Shift")),
        _ => None,
    }
}
