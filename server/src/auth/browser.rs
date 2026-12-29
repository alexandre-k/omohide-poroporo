//! Bringing a login back to the iPhone browser it started in.
//!
//! LINE's login opens the LINE app, and the app opens the callback in the phone's default
//! browser. Only the browser that started the login holds the cookie to finish it. So LINE's
//! `state` says which browser that is, and a callback that lands elsewhere is passed on to it,
//! unread.

/// The iPhone and iPad browsers that a link can open by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Safari,
    Chrome,
}

impl Browser {
    pub fn name(self) -> &'static str {
        match self {
            Browser::Safari => "safari",
            Browser::Chrome => "chrome",
        }
    }

    /// `None` where the login stays put (LINE's own browser, a computer's Chrome) or no link
    /// leads back. An iPad calls itself a Mac, so Safari on a Mac counts too; LINE opens no app
    /// there and comes back to the same browser.
    pub fn from_user_agent(user_agent: &str) -> Option<Self> {
        let has = |part: &str| user_agent.contains(part);
        if has("CriOS/") {
            return Some(Browser::Chrome);
        }
        let others = [
            "Line/",
            "FxiOS/",
            "EdgiOS/",
            "OPT/",
            "OPiOS/",
            "GSA/",
            "Ddg/",
            "DuckDuckGo/",
        ];
        let safari = has("Mac OS X") && has(" Version/") && has(" Safari/");
        (safari && !others.into_iter().any(has)).then_some(Browser::Safari)
    }

    /// The state is no secret and anybody can write one: this only picks what a page offers.
    pub fn from_login_state(state: &str) -> Option<Self> {
        [Browser::Safari, Browser::Chrome]
            .into_iter()
            .find(|browser| state.starts_with(&format!("{}-", browser.name())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)";

    #[test]
    fn only_browsers_with_a_way_back_are_named() {
        let safari = Some(Browser::Safari);
        for (rest, expected) in [
            (" Version/26.1 Mobile/15E148 Safari/604.1", safari),
            (
                " CriOS/143.0.7499.38 Mobile/15E148 Safari/604.1",
                Some(Browser::Chrome),
            ),
            (" FxiOS/146.0 Mobile/15E148 Safari/604.1", None),
            (
                " Version/18.0 EdgiOS/143.0.0.0 Mobile/15E148 Safari/604.1",
                None,
            ),
            (" Mobile/15E148 Safari Line/15.19.0", None),
            // The album on the home screen.
            (" Mobile/15E148", None),
        ] {
            assert_eq!(
                Browser::from_user_agent(&format!("{IPHONE}{rest}")),
                expected,
                "{rest}"
            );
        }
        let ipad = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Safari/605.1.15";
        assert_eq!(Browser::from_user_agent(ipad), safari);
        for other in [
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36",
            "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Mobile Safari/537.36",
            "Mozilla/5.0 (Linux; Android 16; Pixel 9 Build/X; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/143.0.0.0 Mobile Safari/537.36 Line/15.19.0/IAB",
        ] {
            assert_eq!(Browser::from_user_agent(other), None, "{other}");
        }
    }

    #[test]
    fn a_state_names_its_browser() {
        for browser in [Browser::Safari, Browser::Chrome] {
            let state = format!("{}-abc", browser.name());
            assert_eq!(Browser::from_login_state(&state), Some(browser));
        }
        assert_eq!(Browser::from_login_state("abc"), None);
    }
}
