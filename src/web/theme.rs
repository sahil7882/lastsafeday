//! Light or dark. The page starts with the system's mode until the user chooses.
//!
//! The choice is kept in a cookie, because browsers share cookies between the
//! ports of this computer, and the page has another port at every start.

use axum::extract::FromRequestParts;
use axum::http::header::COOKIE;
use axum::http::request::Parts;
use serde::Deserialize;
use std::convert::Infallible;

const NAME: &str = "lastsafeday-theme";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
}

/// The user's choice, if there is one.
#[derive(Clone, Copy)]
pub struct Chosen(pub Option<Theme>);

impl Theme {
    fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// Kept for a year. Other websites never get it.
    pub fn cookie(self) -> String {
        format!(
            "{NAME}={}; Path=/; Max-Age=31536000; SameSite=Strict",
            self.name()
        )
    }
}

impl Chosen {
    /// For the page's root element. Empty for the system's mode.
    pub fn name(self) -> &'static str {
        self.0.map_or("", Theme::name)
    }

    fn read(cookies: &str) -> Self {
        let mut all = cookies.split(';').filter_map(|c| c.trim().split_once('='));
        let value = all.find(|(name, _)| *name == NAME).map(|(_, v)| v);
        Self(
            [Theme::Light, Theme::Dark]
                .into_iter()
                .find(|t| value == Some(t.name())),
        )
    }
}

impl<S: Sync> FromRequestParts<S> for Chosen {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        let cookies = parts.headers.get(COOKIE).and_then(|c| c.to_str().ok());
        Ok(cookies.map_or(Self(None), Self::read))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_known_choice_is_used() {
        for (cookies, expected) in [
            ("lastsafeday-theme=dark", "dark"),
            ("a=b; lastsafeday-theme=light; c=d", "light"),
            ("theme=dark", ""),
            ("lastsafeday-theme=\"><script>", ""),
            ("lastsafeday-theme", ""),
            ("", ""),
        ] {
            assert_eq!(Chosen::read(cookies).name(), expected, "{cookies}");
        }
    }
}
