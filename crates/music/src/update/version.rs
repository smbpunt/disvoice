//! Name of a release of `yt-dlp`.

use std::fmt;
use std::str::FromStr;

/// Digits of each part: year, month, day, time.
const PARTS: [usize; 4] = [4, 2, 2, 6];

/// Not the name of a nightly release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not the name of a release")]
pub struct VersionError;

/// Name of a nightly release, `2026.12.22.232701`: digits and points only,
/// hence safe in an address and as the name of a folder. Every part has a
/// fixed width: the order of the texts is that of the releases.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReleaseVersion(String);

impl ReleaseVersion {
    /// Its text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for ReleaseVersion {
    type Err = VersionError;

    fn from_str(text: &str) -> Result<Self, VersionError> {
        let parts: Vec<&str> = text.split('.').collect();
        let right = |(part, width): (&&str, usize)| {
            part.len() == width && part.bytes().all(|byte| byte.is_ascii_digit())
        };
        if parts.len() == PARTS.len() && parts.iter().zip(PARTS).all(right) {
            Ok(Self(text.to_owned()))
        } else {
            Err(VersionError)
        }
    }
}

impl fmt::Display for ReleaseVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_read_or_refused() {
        let name = "2026.12.22.232701";
        assert_eq!(name.parse::<ReleaseVersion>().unwrap().as_str(), name);
        for refused in [
            "",
            "2026.12.22",
            "2026.12.22.232701.1",
            "2026.12.22.23270",
            "2026.12.2.2232701",
            "../../2026",
            "2026.12.22./etc/x",
            "2026.12.22.2327 1",
            "2026.12.22.232701\n",
            "2026.12.22.２３",
            "+026.12.22.232701",
        ] {
            assert_eq!(
                refused.parse::<ReleaseVersion>(),
                Err(VersionError),
                "{refused}"
            );
        }
    }

    #[test]
    fn the_newest_is_the_greatest() {
        let version = |text: &str| text.parse::<ReleaseVersion>().unwrap();
        let mut releases = [
            version("2027.01.01.000000"),
            version("2026.12.22.232701"),
            version("2026.02.28.235959"),
            version("2026.12.22.090000"),
        ];
        releases.sort();
        assert_eq!(
            releases.map(|release| release.to_string()),
            [
                "2026.02.28.235959",
                "2026.12.22.090000",
                "2026.12.22.232701",
                "2027.01.01.000000"
            ]
        );
    }
}
