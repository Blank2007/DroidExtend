//! Semantic version parsing, comparison and formatting.
//!
//! The workspace version ([`VERSION`], inherited from the root `Cargo.toml`)
//! follows SemVer 2.0: `major.minor.patch` with an optional pre-release suffix
//! such as `-beta.1`. Build metadata (`+...`) is rejected because nothing in
//! DroidExtend consumes it. No external semver crate is used in stage 1.

use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use crate::error::{DxError, Result};
use crate::VERSION;

/// A parsed semantic version: `major.minor.patch` plus an optional pre-release.
///
/// `pre` is empty for a final release; otherwise it holds the dot-separated
/// pre-release identifiers exactly as written, for example `beta.1`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Version {
    /// Major version number.
    pub major: u64,
    /// Minor version number.
    pub minor: u64,
    /// Patch version number.
    pub patch: u64,
    /// Pre-release identifiers joined by `.`; empty means a final release.
    pub pre: String,
}

impl Version {
    /// Parse a version string.
    ///
    /// Leading and trailing whitespace is ignored and a single leading `v` or
    /// `V` is optional. The core must be exactly `X.Y.Z`; an optional `-pre`
    /// suffix is accepted where `pre` is non-empty and every dot-separated
    /// identifier is non-empty and uses only ASCII letters, ASCII digits and
    /// `-`. Build metadata (`+...`), extra or empty segments and whitespace
    /// inside the value are rejected with [`DxError::invalid`].
    ///
    /// # Errors
    ///
    /// Returns [`DxError::InvalidInput`] when `input` is not a valid version.
    pub fn parse(input: &str) -> Result<Version> {
        let trimmed = input.trim();
        let body = match trimmed.as_bytes().first().copied() {
            Some(b'v' | b'V') => &trimmed[1..],
            _ => trimmed,
        };
        let (core, pre) = match body.split_once('-') {
            Some((core, pre)) => {
                validate_pre(input, pre)?;
                (core, pre)
            }
            None => (body, ""),
        };
        let mut parts = core.split('.');
        let major = parse_number(input, "major", parts.next())?;
        let minor = parse_number(input, "minor", parts.next())?;
        let patch = parse_number(input, "patch", parts.next())?;
        if parts.next().is_some() {
            return Err(DxError::invalid(format!(
                "invalid version `{input}`: expected exactly three numeric components"
            )));
        }
        Ok(Self {
            major,
            minor,
            patch,
            pre: pre.to_owned(),
        })
    }

    /// Parse [`VERSION`], the single workspace version source.
    ///
    /// # Panics
    ///
    /// Panics if the workspace version is not valid SemVer; unit tests assert
    /// that the current `[workspace.package]` version parses.
    #[must_use]
    pub fn current() -> Version {
        Version::parse(VERSION).expect("workspace VERSION must be valid SemVer")
    }

    /// Returns `true` when the version carries a non-empty pre-release suffix.
    #[must_use]
    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

fn parse_number(input: &str, name: &str, part: Option<&str>) -> Result<u64> {
    let part = part.filter(|value| !value.is_empty()).ok_or_else(|| {
        DxError::invalid(format!(
            "invalid version `{input}`: missing {name} component"
        ))
    })?;
    if !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(DxError::invalid(format!(
            "invalid version `{input}`: {name} component `{part}` must be numeric"
        )));
    }
    part.parse::<u64>().map_err(|_| {
        DxError::invalid(format!(
            "invalid version `{input}`: {name} component overflows u64"
        ))
    })
}

fn validate_pre(input: &str, pre: &str) -> Result<()> {
    if pre.is_empty() {
        return Err(DxError::invalid(format!(
            "invalid version `{input}`: empty pre-release"
        )));
    }
    for ident in pre.split('.') {
        if ident.is_empty() {
            return Err(DxError::invalid(format!(
                "invalid version `{input}`: empty pre-release identifier"
            )));
        }
        if !ident
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(DxError::invalid(format!(
                "invalid version `{input}`: pre-release identifier `{ident}` may only contain ASCII letters, digits and '-'"
            )));
        }
    }
    Ok(())
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre)?;
        }
        Ok(())
    }
}

impl FromStr for Version {
    type Err = DxError;

    fn from_str(input: &str) -> Result<Self> {
        Self::parse(input)
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(|| compare_pre(&self.pre, &other.pre))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_pre(left: &str, right: &str) -> Ordering {
    match (left.is_empty(), right.is_empty()) {
        (true, true) => Ordering::Equal,
        // A version without a pre-release has higher precedence.
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            let mut left_ids = left.split('.');
            let mut right_ids = right.split('.');
            loop {
                match (left_ids.next(), right_ids.next()) {
                    (Some(left_id), Some(right_id)) => {
                        let ordering = compare_identifier(left_id, right_id);
                        if ordering != Ordering::Equal {
                            return ordering;
                        }
                    }
                    // A shorter identifier list has lower precedence.
                    (Some(_), None) => return Ordering::Greater,
                    (None, Some(_)) => return Ordering::Less,
                    (None, None) => return Ordering::Equal,
                }
            }
        }
    }
}

fn compare_identifier(left: &str, right: &str) -> Ordering {
    let left_numeric = left.bytes().all(|byte| byte.is_ascii_digit());
    let right_numeric = right.bytes().all(|byte| byte.is_ascii_digit());
    match (left_numeric, right_numeric) {
        (true, true) => {
            // Compare numeric identifiers by value without parsing: strip
            // leading zeros and compare magnitude, then fall back to the raw
            // text so the ordering stays total (and consistent with derived
            // equality) when two spellings have the same numeric value.
            let left_significant = left.trim_start_matches('0');
            let right_significant = right.trim_start_matches('0');
            left_significant
                .len()
                .cmp(&right_significant.len())
                .then_with(|| left_significant.cmp(right_significant))
                .then_with(|| left.cmp(right))
        }
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => left.cmp(right),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;
    use std::collections::HashSet;

    fn parse(input: &str) -> Version {
        Version::parse(input).expect("valid version")
    }

    #[test]
    fn parses_core_versions() {
        assert_eq!(
            parse("2.4.9"),
            Version {
                major: 2,
                minor: 4,
                patch: 9,
                pre: String::new(),
            }
        );
        assert!(!parse("2.4.9").is_prerelease());

        assert_eq!(
            parse("0.0.0"),
            Version {
                major: 0,
                minor: 0,
                patch: 0,
                pre: String::new(),
            }
        );

        let beta = parse("3.0.0-beta.1");
        assert_eq!(beta.major, 3);
        assert_eq!(beta.minor, 0);
        assert_eq!(beta.patch, 0);
        assert_eq!(beta.pre, "beta.1");
        assert!(beta.is_prerelease());
    }

    #[test]
    fn accepts_optional_v_prefix_and_surrounding_whitespace() {
        assert_eq!(parse("v3.0.0"), parse("3.0.0"));
        assert_eq!(parse("V3.0.0"), parse("3.0.0"));
        assert_eq!(parse("  v3.0.0  "), parse("3.0.0"));
        assert_eq!(parse("\t2.4.9\n"), parse("2.4.9"));
        assert_eq!(parse("v3.0.0-beta.1"), parse("3.0.0-beta.1"));
    }

    #[test]
    fn display_round_trips() {
        for text in [
            "3.0.0-beta.1",
            "2.4.9",
            "0.0.0",
            "1.2.3-rc.1",
            "1.2.3-alpha.beta",
        ] {
            let version = parse(text);
            assert_eq!(version.to_string(), text);
            assert_eq!(parse(&version.to_string()), version);
        }
        assert_eq!(parse("v3.0.0").to_string(), "3.0.0");
        assert_eq!(parse(" 3.0.0-beta.1 ").to_string(), "3.0.0-beta.1");
    }

    #[test]
    fn current_parses_the_workspace_version() {
        let current = Version::current();
        assert_eq!(current, parse(VERSION));
        assert_eq!(current, parse("3.0.0-beta.10"));
        assert_eq!(current.major, 3);
        assert_eq!(current.minor, 0);
        assert_eq!(current.patch, 0);
        assert_eq!(current.pre, "beta.10");
        assert!(current.is_prerelease());
    }

    #[test]
    fn orders_core_versions_before_prereleases() {
        let ordered = [
            "2.4.9",
            "2.4.10",
            "3.0.0-beta.1",
            "3.0.0-beta.2",
            "3.0.0-beta.10",
            "3.0.0-rc.1",
            "3.0.0",
        ];
        for pair in ordered.windows(2) {
            let left = parse(pair[0]);
            let right = parse(pair[1]);
            assert!(left < right, "{} should sort before {}", pair[0], pair[1]);
            assert!(right > left, "{} should sort after {}", pair[1], pair[0]);
            assert_eq!(left.cmp(&right), Ordering::Less);
        }
    }

    #[test]
    fn orders_identifier_sequences() {
        assert!(parse("1.0.0-alpha") < parse("1.0.0-alpha.1"));
        assert!(parse("1.0.0-alpha.1") < parse("1.0.0-alpha.beta"));
        assert!(parse("1.0.0-alpha.beta") < parse("1.0.0-beta"));
        assert!(parse("1.0.0-beta") < parse("1.0.0-beta.2"));
        assert!(parse("1.0.0-beta.2") < parse("1.0.0-beta.11"));
        assert!(parse("1.0.0-beta.11") < parse("1.0.0-rc.1"));
        assert!(parse("1.0.0-rc.1") < parse("1.0.0"));
    }

    #[test]
    fn numeric_identifiers_compare_by_value_and_before_text() {
        assert!(parse("1.0.0-2") < parse("1.0.0-10"));
        assert!(parse("1.0.0-010") > parse("1.0.0-2"));
        assert!(parse("1.0.0-1") < parse("1.0.0-alpha"));
        assert!(parse("1.0.0-999999999999999999999") < parse("1.0.0-1000000000000000000000"));
        // Case is significant in the ASCII byte ordering.
        assert!(parse("1.0.0-ALPHA") < parse("1.0.0-alpha"));
        assert!(parse("1.0.0-a") < parse("1.0.0-a-1"));
    }

    #[test]
    fn rejects_invalid_inputs() {
        let cases = [
            "",
            "3",
            "3.0",
            "3.0.0.0",
            "3.0.0-",
            "3.0.0-.",
            "3.0.0-a..b",
            "3.0.0+x",
            "a.b.c",
            "3.0.0 beta",
            "-1.0.0",
            " ",
            "v",
            "vv3.0.0",
            "3..0",
            "3.0.",
            "3.0.0-+",
            "3.0.0-a b",
            "3.0.0-beta.1+",
        ];
        for case in cases {
            assert!(
                Version::parse(case).is_err(),
                "expected `{case}` to be rejected"
            );
        }
        match Version::parse("nope") {
            Err(DxError::InvalidInput(message)) => assert!(message.contains("nope")),
            other => panic!("expected InvalidInput, got {other:?}"),
        }
    }

    #[test]
    fn from_str_implementation_round_trips() {
        let parsed: Version = "3.0.0-beta.1".parse().expect("FromStr");
        assert_eq!(parsed, parse("3.0.0-beta.1"));
        assert!("not-a-version".parse::<Version>().is_err());
    }

    #[test]
    fn sorting_uses_semver_order() {
        let mut versions = [
            parse("3.0.0"),
            parse("3.0.0-beta.2"),
            parse("2.4.10"),
            parse("3.0.0-beta.10"),
            parse("2.4.9"),
            parse("3.0.0-beta.1"),
            parse("3.0.0-rc.1"),
        ];
        versions.sort();
        let sorted: Vec<String> = versions.iter().map(ToString::to_string).collect();
        assert_eq!(
            sorted,
            vec![
                "2.4.9",
                "2.4.10",
                "3.0.0-beta.1",
                "3.0.0-beta.2",
                "3.0.0-beta.10",
                "3.0.0-rc.1",
                "3.0.0",
            ]
        );
    }

    #[test]
    fn hashing_and_equality_follow_the_parsed_fields() {
        let mut set = HashSet::new();
        set.insert(parse("3.0.0-beta.1"));
        set.insert(parse("v3.0.0-beta.1"));
        set.insert(parse("3.0.0-beta.1 "));
        assert_eq!(set.len(), 1);
        set.insert(parse("3.0.0-beta.2"));
        set.insert(parse("3.0.0"));
        assert_eq!(set.len(), 3);
        assert_ne!(parse("3.0.0-beta.1"), parse("3.0.0-beta.2"));

        let a = parse("1.2.3-rc.1");
        let b = Version {
            major: 1,
            minor: 2,
            patch: 3,
            pre: "rc.1".to_owned(),
        };
        assert_eq!(a, b);
        assert_eq!(a.cmp(&b), Ordering::Equal);
    }
}
