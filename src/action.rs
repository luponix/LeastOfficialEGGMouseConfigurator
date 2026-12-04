use std::fmt;

use anyhow::{Context, Result, bail};

use crate::model::ButtonLayout;

const TYPE_KEY: u8 = 0x02;
const TYPE_FIXED_CPI: u8 = 0x0C;
const TYPE_DISABLED: u8 = 0xFF;

const MOD_CTRL: u8 = 0x01;
const MOD_SHIFT: u8 = 0x02;
const MOD_ALT: u8 = 0x04;
const MOD_WIN: u8 = 0x08;
const MODIFIERS: [(u8, &str); 4] = [(MOD_CTRL, "ctrl"), (MOD_SHIFT, "shift"), (MOD_ALT, "alt"), (MOD_WIN, "win")];

/// One button slot without its click-filter byte: `type, value, a (u16 LE), b (u16 LE)`.
/// Parameterless actions differ per model, so they come from its `ButtonLayout`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Named(&'static str),
    /// `usage` is a USB HID keyboard usage ID.
    Key { modifiers: u8, usage: u16 },
    FixedCpi { x: u16, y: u16 },
    Disabled,
    Unknown([u8; 6]),
}

impl Action {
    /// Actions without parameters, in menu order.
    pub fn presets(buttons: &ButtonLayout) -> impl Iterator<Item = Action> {
        buttons.actions.iter().map(|(name, ..)| Action::Named(name)).chain([Action::Disabled])
    }

    pub fn decode(b: [u8; 6], buttons: &ButtonLayout) -> Self {
        let a = u16::from_le_bytes([b[2], b[3]]);
        let second = u16::from_le_bytes([b[4], b[5]]);
        match b[0] {
            TYPE_KEY => Action::Key { modifiers: b[1], usage: a },
            TYPE_FIXED_CPI => Action::FixedCpi { x: a, y: second },
            TYPE_DISABLED => Action::Disabled,
            ty => match buttons.actions.iter().find(|(_, t, v, _)| *t == ty && *v == b[1]) {
                Some((name, ..)) => Action::Named(name),
                None => Action::Unknown(b),
            },
        }
    }

    pub fn encode(self, buttons: &ButtonLayout) -> [u8; 6] {
        let (ty, value, a, b) = match self {
            Action::Named(name) => {
                let (_, ty, value, a) = buttons.actions.iter().find(|(n, ..)| *n == name).unwrap();
                (*ty, *value, *a, 0)
            }
            Action::Key { modifiers, usage } => (TYPE_KEY, modifiers, usage, 0),
            Action::FixedCpi { x, y } => (TYPE_FIXED_CPI, 0, x, y),
            Action::Disabled => (TYPE_DISABLED, 0, 0, 0),
            Action::Unknown(raw) => return raw,
        };
        let [a0, a1] = a.to_le_bytes();
        let [b0, b1] = b.to_le_bytes();
        [ty, value, a0, a1, b0, b1]
    }

    /// Accepts e.g. `back`, `disabled`, `cpi:800`, `cpi:800x400`, `key:ctrl+shift+f5`.
    pub fn parse(text: &str, buttons: &ButtonLayout) -> Result<Self> {
        let text = text.to_ascii_lowercase();
        if text == "disabled" {
            return Ok(Action::Disabled);
        }
        if let Some((name, ..)) = buttons.actions.iter().find(|(n, ..)| *n == text) {
            return Ok(Action::Named(name));
        }
        if let Some(cpi) = text.strip_prefix("cpi:") {
            let (x, y) = cpi.split_once('x').unwrap_or((cpi, cpi));
            let parse = |s: &str| s.parse::<u16>().with_context(|| format!("invalid CPI {s:?}"));
            return Ok(Action::FixedCpi { x: parse(x)?, y: parse(y)? });
        }
        if let Some(combo) = text.strip_prefix("key:") {
            let mut modifiers = 0;
            let mut usage = None;
            for part in combo.split('+') {
                match MODIFIERS.iter().find(|(_, n)| *n == part) {
                    Some((bit, _)) => modifiers |= bit,
                    None if usage.is_none() => usage = Some(key_usage(part)?),
                    None => bail!("only one non-modifier key allowed in {combo:?}"),
                }
            }
            let usage = usage.with_context(|| format!("no key in {combo:?}"))?;
            return Ok(Action::Key { modifiers, usage });
        }
        let named: Vec<_> = buttons.actions.iter().map(|(n, ..)| *n).collect();
        bail!(
            "unknown action {text:?}; use one of {}, disabled, cpi:<n>[x<m>], key:[ctrl+][shift+][alt+][win+]<key>",
            named.join(", ")
        )
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Action::Named(name) => f.write_str(name),
            Action::Key { modifiers, usage } => {
                f.write_str("key:")?;
                for (bit, name) in MODIFIERS {
                    if modifiers & bit != 0 {
                        write!(f, "{name}+")?;
                    }
                }
                match key_name(*usage) {
                    Some(name) => f.write_str(&name),
                    None => write!(f, "{usage:#06x}"),
                }
            }
            Action::FixedCpi { x, y } if x == y => write!(f, "cpi:{x}"),
            Action::FixedCpi { x, y } => write!(f, "cpi:{x}x{y}"),
            Action::Disabled => f.write_str("disabled"),
            Action::Unknown(raw) => write!(f, "unknown {:02x?}", raw),
        }
    }
}

/// Non-alphanumeric keys by HID usage ID.
const KEY_NAMES: [(u16, &str); 29] = [
    (0x28, "enter"),
    (0x29, "esc"),
    (0x2A, "backspace"),
    (0x2B, "tab"),
    (0x2C, "space"),
    (0x2D, "minus"),
    (0x2E, "equal"),
    (0x2F, "leftbracket"),
    (0x30, "rightbracket"),
    (0x31, "backslash"),
    (0x33, "semicolon"),
    (0x34, "apostrophe"),
    (0x35, "grave"),
    (0x36, "comma"),
    (0x37, "period"),
    (0x38, "slash"),
    (0x39, "capslock"),
    (0x46, "printscreen"),
    (0x47, "scrolllock"),
    (0x48, "pause"),
    (0x49, "insert"),
    (0x4A, "home"),
    (0x4B, "pageup"),
    (0x4C, "delete"),
    (0x4D, "end"),
    (0x4E, "pagedown"),
    (0x4F, "right"),
    (0x50, "left"),
    (0x51, "down"),
];

fn key_usage(name: &str) -> Result<u16> {
    let bytes = name.as_bytes();
    let usage = match name {
        _ if bytes.len() == 1 && bytes[0].is_ascii_lowercase() => 0x04 + (bytes[0] - b'a') as u16,
        "0" => 0x27,
        _ if bytes.len() == 1 && bytes[0].is_ascii_digit() => 0x1E + (bytes[0] - b'1') as u16,
        "up" => 0x52,
        _ => {
            if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
                match n {
                    1..=12 => 0x3A + n - 1,
                    13..=24 => 0x68 + n - 13,
                    _ => bail!("unknown key {name:?}"),
                }
            } else if let Some((usage, _)) = KEY_NAMES.iter().find(|(_, n)| *n == name) {
                *usage
            } else if let Some(hex) = name.strip_prefix("0x") {
                u16::from_str_radix(hex, 16).with_context(|| format!("invalid usage {name:?}"))?
            } else {
                bail!("unknown key {name:?} (use a-z, 0-9, f1-f24, a named key or a raw HID usage like 0x68)")
            }
        }
    };
    Ok(usage)
}

fn key_name(usage: u16) -> Option<String> {
    match usage {
        0x04..=0x1D => Some(((b'a' + (usage - 0x04) as u8) as char).to_string()),
        0x1E..=0x26 => Some(((b'1' + (usage - 0x1E) as u8) as char).to_string()),
        0x27 => Some("0".into()),
        0x3A..=0x45 => Some(format!("f{}", usage - 0x3A + 1)),
        0x68..=0x73 => Some(format!("f{}", usage - 0x68 + 13)),
        0x52 => Some("up".into()),
        _ => KEY_NAMES.iter().find(|(u, _)| *u == usage).map(|(_, n)| n.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{op1_8k, op1w_4k_v2};

    const BUTTONS: &ButtonLayout = &op1w_4k_v2::MODEL.layout.buttons;

    #[test]
    fn decodes_slots_read_from_a_real_mouse() {
        let slots: [[u8; 6]; 8] = [
            [0x00, 0x01, 0, 0, 0, 0],
            [0x00, 0x02, 0, 0, 0, 0],
            [0x00, 0x04, 0, 0, 0, 0],
            [0x00, 0x08, 0, 0, 0, 0],
            [0x00, 0x10, 0, 0, 0, 0],
            [0x09, 0xF1, 0, 0, 0, 0],
            [0x01, 0x01, 0, 0, 0, 0],
            [0x01, 0xFF, 0, 0, 0, 0],
        ];
        let names: Vec<String> = slots.iter().map(|s| Action::decode(*s, BUTTONS).to_string()).collect();
        assert_eq!(names, ["left", "right", "middle", "back", "forward", "cpi-loop", "wheel-up", "wheel-down"]);
    }

    #[test]
    fn parse_and_encode_round_trip() {
        for buttons in [BUTTONS, &op1_8k::MODEL.layout.buttons] {
            for text in ["back", "disabled", "cpi:800", "cpi:800x400", "key:ctrl+shift+f5", "key:a", "volume-up"] {
                let action = Action::parse(text, buttons).unwrap();
                assert_eq!(Action::decode(action.encode(buttons), buttons), action, "{text}");
                assert_eq!(action.to_string(), text);
            }
        }
    }

    #[test]
    fn key_encoding_matches_official_layout() {
        let action = Action::parse("key:ctrl+alt+delete", BUTTONS).unwrap();
        assert_eq!(action.encode(BUTTONS), [TYPE_KEY, MOD_CTRL | MOD_ALT, 0x4C, 0x00, 0, 0]);
    }

    /// Bytes the official tools (OP1 8k v1.12, OP1w 4k v2 v1.00) write for these menu entries.
    #[test]
    fn encoding_matches_official_tools() {
        for buttons in [BUTTONS, &op1_8k::MODEL.layout.buttons] {
            let encode = |text| Action::parse(text, buttons).unwrap().encode(buttons);
            assert_eq!(encode("browser"), [0x18, 0x96, 0x01, 0x00, 0, 0]);
            assert_eq!(encode("explorer"), [0x18, 0x94, 0x01, 0x00, 0, 0]);
            assert_eq!(encode("cpi-loop"), [0x09, 0xF1, 0, 0, 0, 0]);
            assert_eq!(encode("cpi:800x400"), [0x0C, 0x00, 0x20, 0x03, 0x90, 0x01]);
        }
    }
}
