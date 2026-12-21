use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::CoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListLabel {
    Bullet,
    Number(i32),
    Continuation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListStyle {
    pub level: u8,
    pub label: ListLabel,
}

impl ListStyle {
    pub fn from_style(style: &str) -> Option<Self> {
        let (level, label) = style.strip_prefix("RevayatList-")?.split_once('-')?;
        let level = level.parse().ok()?;
        if !(1..=9).contains(&level) {
            return None;
        }
        let label = match label {
            "bullet" => ListLabel::Bullet,
            "continuation" => ListLabel::Continuation,
            _ => ListLabel::Number(label.strip_prefix('n')?.parse().ok()?),
        };
        Some(Self { level, label })
    }

    pub fn paragraph_style(self) -> String {
        let level = self.level;
        match self.label {
            ListLabel::Bullet => format!("RevayatList-{level}-bullet"),
            ListLabel::Number(ordinal) => format!("RevayatList-{level}-n{ordinal}"),
            ListLabel::Continuation => format!("RevayatList-{level}-continuation"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageGeometry {
    pub width_twips: u32,
    pub height_twips: u32,
    pub margin_top_twips: u32,
    pub margin_bottom_twips: u32,
    pub margin_inner_twips: u32,
    pub margin_outer_twips: u32,
    pub orientation: Orientation,
}

impl Default for PageGeometry {
    fn default() -> Self {
        Self {
            width_twips: 9354,
            height_twips: 13323,
            margin_top_twips: 1240,
            margin_bottom_twips: 1240,
            margin_inner_twips: 1240,
            margin_outer_twips: 1000,
            orientation: Orientation::Portrait,
        }
    }
}

impl PageGeometry {
    pub fn from_points(width: f64, height: f64, margins: [f64; 4]) -> Result<Self, CoreError> {
        let [top, bottom, inner, outer] = margins;
        let page = Self {
            width_twips: points_to_twips(width)?,
            height_twips: points_to_twips(height)?,
            margin_top_twips: points_to_twips(top)?,
            margin_bottom_twips: points_to_twips(bottom)?,
            margin_inner_twips: points_to_twips(inner)?,
            margin_outer_twips: points_to_twips(outer)?,
            orientation: if width > height {
                Orientation::Landscape
            } else {
                Orientation::Portrait
            },
        };
        page.validate()?;
        Ok(page)
    }

    pub fn validate(&self) -> Result<(), CoreError> {
        if self
            .margin_top_twips
            .saturating_add(self.margin_bottom_twips)
            >= self.height_twips
            || self
                .margin_inner_twips
                .saturating_add(self.margin_outer_twips)
                >= self.width_twips
        {
            return Err(CoreError::InvalidLayout(
                "page dimensions must leave room inside the margins",
            ));
        }
        Ok(())
    }
}

pub fn points_to_twips(points: f64) -> Result<u32, CoreError> {
    let rounded = (points * 20.0).round_ties_even();
    if !points.is_finite() || points < 0.0 || rounded > f64::from(u32::MAX) {
        return Err(CoreError::InvalidLayout(
            "points must be finite and fit in nonnegative twips",
        ));
    }
    Ok(rounded as u32)
}

pub fn twips_to_points(twips: u32) -> f64 {
    f64::from(twips) / 20.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranslationEligibility {
    Eligible,
    EmptySource,
    VerbatimOnly,
    AlreadyTranslated,
    StaleSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NonProse {
    Numbers,
    Identifier,
}

fn latin_digit(ch: char) -> char {
    match ch {
        '۰'..='۹' => char::from(b'0' + (ch as u32 - '۰' as u32) as u8),
        '٠'..='٩' => char::from(b'0' + (ch as u32 - '٠' as u32) as u8),
        _ => ch,
    }
}

impl NonProse {
    pub fn preserves(self, source: &str, target: &str) -> bool {
        source == target
            || self == Self::Numbers
                && source
                    .chars()
                    .map(latin_digit)
                    .eq(target.chars().map(latin_digit))
    }
}

pub fn non_prose(text: &str) -> Option<NonProse> {
    let text = text.trim();
    let digit = |ch| latin_digit(ch).is_ascii_digit();
    if text.starts_with(digit)
        && text.ends_with(digit)
        && text
            .chars()
            .all(|ch| digit(ch) || matches!(ch, ' ' | '\t' | '-' | '/' | '.' | ',' | '٫' | '٬'))
    {
        return Some(NonProse::Numbers);
    }
    static IDENTIFIER: LazyLock<Result<regex::Regex, regex::Error>> = LazyLock::new(|| {
        regex::Regex::new(
            r"\A(?:[A-Z]{1,12}-[0-9]{1,16}|v[0-9]+(?:\.[0-9]+)+|ISBN(?:-1[03])? [0-9][0-9 -]*[0-9X])\z",
        )
    });
    static URL: LazyLock<Result<regex::Regex, regex::Error>> = LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"\A(?i:https?)://(?<host>(?:[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?\.)+[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?)",
            r"(?::(?<port>[0-9]{1,5}))?(?:[/\?](?:[\p{L}\p{N}\p{M}._~!$&'()*+,;=:@/?-]|%[0-9A-Fa-f]{2})*)?",
            r"(?:#(?:[\p{L}\p{N}\p{M}._~!$&'()*+,;=:@/?-]|%[0-9A-Fa-f]{2})*)?\z"
        ))
    });
    let url = URL
        .as_ref()
        .ok()
        .and_then(|pattern| pattern.captures(text))
        .is_some_and(|parts| {
            let host = &parts["host"];
            (host.bytes().any(|byte| byte.is_ascii_alphabetic())
                || host.parse::<std::net::Ipv4Addr>().is_ok())
                && parts
                    .name("port")
                    .is_none_or(|value| value.as_str().parse::<u16>().is_ok())
        });
    (url || IDENTIFIER
        .as_ref()
        .is_ok_and(|pattern| pattern.is_match(text)))
    .then_some(NonProse::Identifier)
}

pub fn translation_eligibility(
    source: &str,
    target: Option<&str>,
    expected_source_sha256: Option<&str>,
) -> TranslationEligibility {
    if expected_source_sha256.is_some_and(|hash| hash != crate::sha256_bytes(source.as_bytes())) {
        TranslationEligibility::StaleSource
    } else if source.trim().is_empty() {
        TranslationEligibility::EmptySource
    } else if crate::prose(source).trim().is_empty() {
        TranslationEligibility::VerbatimOnly
    } else if target.is_some_and(|text| !text.trim().is_empty()) {
        TranslationEligibility::AlreadyTranslated
    } else {
        TranslationEligibility::Eligible
    }
}
