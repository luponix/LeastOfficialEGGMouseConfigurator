//! Static description of a supported mouse: how to reach it, how to talk to it and where each
//! setting lives in its config image. Supporting another model means adding a file in `models/`.

use std::time::Duration;

use crate::models;

pub const VENDOR_ID: u16 = 0x3367;

/// Every supported model, in the order they are probed.
pub static MODELS: [&Model; 9] = [
    &models::op1w_4k_v2::MODEL,
    &models::op1w_4k::MODEL,
    &models::xm2w_4k_v2::MODEL,
    &models::xm2w_4k::MODEL,
    &models::op1_8k::MODEL,
    &models::op1_8k_v2::MODEL,
    &models::op1_8k_purple_frost::MODEL,
    &models::xm2_8k::MODEL,
    &models::xm2_8k_v2::MODEL,
];

pub struct Model {
    /// Stable identifier used on the command line and in backups.
    pub key: &'static str,
    pub name: &'static str,
    /// Mouse firmware versions this layout was verified with on hardware; others get a warning
    /// before writes. Empty for models built from the official tool alone: every write asks.
    pub tested_firmware: &'static [&'static str],
    pub interfaces: &'static [Interface],
    pub protocol: Protocol,
    pub layout: Layout,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    Dongle,
    Wired,
}

pub struct Interface {
    pub product_id: u16,
    pub link: Link,
}

/// A delay that depends on whether the mouse is reached through the dongle or the cable.
#[derive(Clone, Copy)]
pub struct Timing {
    pub dongle: Duration,
    pub wired: Duration,
}

impl Timing {
    pub const fn same(delay: Duration) -> Self {
        Self { dongle: delay, wired: delay }
    }

    pub fn on(self, link: Link) -> Duration {
        match link {
            Link::Dongle => self.dongle,
            Link::Wired => self.wired,
        }
    }
}

pub struct Protocol {
    /// Whether the mouse answers with status `0x01`; otherwise any answer counts as success.
    pub reports_status: bool,
    pub info: InfoQuery,
    pub battery: Option<BatteryQuery>,
    pub read_settle: Timing,
    pub write: WriteMethod,
    pub write_settle: Timing,
    pub reset_settle: Timing,
}

/// Absolute byte positions in the answer to `op`.
pub struct InfoQuery {
    pub op: u8,
    pub firmware: (usize, usize),
    pub product_id: Option<usize>,
}

pub struct BatteryQuery {
    pub op: u8,
    /// `None` when only the percentage (payload byte 0) is known, not the voltage after it.
    pub voltage: Option<VoltageSteps>,
}

pub struct VoltageSteps {
    /// (mV, %) knots where the firmware moves to its next percentage step.
    pub steps: &'static [(u16, u8)],
    /// Extrapolation above the last knot.
    pub mv_per_percent_above: f32,
}

pub enum WriteMethod {
    /// Only changed sections are sent, each as one or more `a1` command packets.
    Sections(&'static [Section]),
    /// One feature report `[report_id, op, 0…]` of `report_len` bytes that carries the `copy`
    /// part of the image at the same position. Every other byte is zero, as in the official tool.
    WholeImage { report_id: u8, op: u8, report_len: usize, copy: Span },
}

pub struct Section {
    pub name: &'static str,
    pub op: u8,
    /// Length byte in the packet header, which need not match the bytes sent.
    pub declared_len: u8,
    /// Longer payloads go out in chunks of this size, numbered from 1 in packet byte 6.
    pub chunk_len: usize,
    pub payload: &'static [Span],
}

/// Part of the config image, by absolute byte position.
#[derive(Clone, Copy)]
pub enum Span {
    Byte(usize),
    Range(usize, usize),
    /// A byte the official tool always sends as zero.
    Zero,
}

impl Span {
    pub fn collect(self, image: &[u8]) -> Vec<u8> {
        match self {
            Span::Byte(at) => vec![image[at]],
            Span::Range(at, len) => image[at..at + len].to_vec(),
            Span::Zero => vec![0],
        }
    }
}

impl Section {
    pub fn collect(&self, image: &[u8]) -> Vec<u8> {
        self.payload.iter().flat_map(|span| span.collect(image)).collect()
    }
}

pub struct Layout {
    /// Length of the config read answer including report ID and status.
    pub image_len: usize,
    pub polling: Choices,
    pub cpi: CpiLayout,
    pub lod: LodLayout,
    pub glass_mode: Option<GlassMode>,
    pub toggles: &'static [(Toggle, Location)],
    pub angle_tuning: Option<usize>,
    pub timers: &'static [(Timer, usize)],
    pub buttons: ButtonLayout,
    /// Polling rate key that the firmware does not combine with motion sync.
    pub polling_without_motion_sync: Option<&'static str>,
    /// The only polling byte the official tool offers on the cable.
    pub wired_polling: Option<u8>,
    /// Bytes the official tool rebuilds on every write: (byte, bits it keeps). It writes every
    /// other bit of these bytes as zero, and so does eggconfig.
    pub rebuilt: &'static [(usize, u8)],
}

/// A byte that holds one of a fixed set of values: (byte, CLI key, label).
pub struct Choices {
    pub at: usize,
    pub options: &'static [(u8, &'static str, &'static str)],
}

pub struct CpiLayout {
    pub table: usize,
    pub levels: usize,
    pub count: usize,
    pub active: Option<usize>,
    pub min: u16,
    pub max: u16,
    /// (up to and including this CPI, step).
    pub steps: &'static [(u16, u16)],
    /// Round to the nearest step instead of down.
    pub round_to_nearest: bool,
}

impl CpiLayout {
    pub fn step_at(&self, cpi: u16) -> u16 {
        self.steps.iter().find(|(upto, _)| cpi <= *upto).map_or(1, |s| s.1)
    }
}

pub struct LodLayout {
    pub at: usize,
    /// (byte, distance in mm).
    pub options: &'static [(u8, &'static str)],
}

pub struct GlassMode {
    pub at: usize,
    /// Lift-off distances that replace the normal ones while glass mode is on.
    pub lod_options: Option<&'static [(u8, &'static str)]>,
    /// Byte that glass mode forces to 1 when it is switched on.
    pub forces_on: Option<usize>,
}

#[derive(Clone, Copy)]
pub enum Location {
    /// The whole byte is 0 or 1.
    Byte(usize),
    Bit(usize, u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Sensor,
    Performance,
}

/// On/off settings. The vocabulary is shared by all models; a model lists the ones it has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Toggle {
    AngleSnapping,
    RippleControl,
    LiftoffLed,
    MotionSync,
    ForceMaxFps,
    Slamclick,
    MotionJitterFilter,
    MulticlickUnlocked,
}

impl Toggle {
    pub fn label(self) -> &'static str {
        match self {
            Toggle::AngleSnapping => "Angle snapping",
            Toggle::RippleControl => "Ripple control",
            Toggle::LiftoffLed => "LED on lift-off",
            Toggle::MotionSync => "Motion sync",
            Toggle::ForceMaxFps => "Force max sensor fps",
            Toggle::Slamclick => "Slamclick filter",
            Toggle::MotionJitterFilter => "Motion jitter filter",
            Toggle::MulticlickUnlocked => "Multiclick filter unlocked",
        }
    }

    pub fn group(self) -> Group {
        match self {
            Toggle::AngleSnapping | Toggle::RippleControl | Toggle::LiftoffLed => Group::Sensor,
            _ => Group::Performance,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Timer {
    PowerSaving,
    DeepSleep,
}

impl Timer {
    pub fn label(self) -> &'static str {
        match self {
            Timer::PowerSaving => "Power saving",
            Timer::DeepSleep => "Deep sleep",
        }
    }
}

/// Button slots of `entry_len` bytes each: a 6-byte action and, inside the entry, a filter byte.
pub struct ButtonLayout {
    pub table: usize,
    pub entry_len: usize,
    pub action_at: usize,
    pub filter_at: usize,
    pub slots: &'static [Slot],
    /// Parameterless actions: (name, type byte, value byte, first u16).
    pub actions: &'static [(&'static str, u8, u8, u16)],
}

pub struct Slot {
    pub key: &'static str,
    pub label: &'static str,
    pub filter: FilterKind,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FilterKind {
    None,
    Multiclick,
    MulticlickOrSpdt,
}

impl Model {
    pub fn by_key(key: &str) -> Option<&'static Model> {
        MODELS.into_iter().find(|m| m.key == key)
    }

    pub fn link_of(&self, product_id: u16) -> Option<Link> {
        self.interfaces.iter().find(|i| i.product_id == product_id).map(|i| i.link)
    }

    pub fn product_ids(&self) -> Vec<u16> {
        self.interfaces.iter().map(|i| i.product_id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Catches typos in models that nobody could test on hardware.
    #[test]
    fn every_model_fits_its_config_image() {
        for (i, model) in MODELS.iter().enumerate() {
            let name = model.key;
            assert!(MODELS[..i].iter().all(|m| m.key != model.key), "{name}: duplicate key");
            for interface in model.interfaces {
                let others = MODELS.iter().filter(|m| m.link_of(interface.product_id).is_some()).count();
                assert!(interface.link == Link::Dongle || others == 1, "{name}: cable PID shared");
            }
            if model.interfaces.iter().any(|i| i.link == Link::Dongle) {
                assert!(model.protocol.info.product_id.is_some(), "{name}: dongle model cannot be identified");
            }
            let l = &model.layout;
            let image = vec![0u8; l.image_len];
            let fits = |at: usize, len: usize| assert!(at + len <= l.image_len, "{name}: byte {at} outside the image");
            fits(l.polling.at, 1);
            fits(l.cpi.table, l.cpi.levels * 5);
            fits(l.lod.at, 1);
            fits(l.buttons.table, l.buttons.slots.len() * l.buttons.entry_len);
            let toggles = l.toggles.iter().map(|(_, Location::Byte(at) | Location::Bit(at, _))| *at);
            let timers = l.timers.iter().map(|(_, at)| *at);
            let glass = l.glass_mode.as_ref().map(|g| g.at);
            let rebuilt = l.rebuilt.iter().map(|(at, _)| *at);
            for at in toggles.chain(timers).chain(glass).chain(l.cpi.active).chain(l.angle_tuning).chain(rebuilt) {
                fits(at, 1);
            }
            if let Some(byte) = l.wired_polling {
                assert!(l.polling.options.iter().any(|o| o.0 == byte), "{name}: unknown wired polling byte");
            }
            assert_eq!(l.cpi.steps.last().map(|s| s.0), Some(l.cpi.max), "{name}: CPI steps end below max");
            match model.protocol.write {
                WriteMethod::Sections(sections) => {
                    for section in sections {
                        section.collect(&image);
                    }
                }
                WriteMethod::WholeImage { report_len, copy: Span::Range(at, len), .. } => {
                    fits(at, len);
                    assert!(at + len <= report_len, "{name}: copy outside the report");
                }
                WriteMethod::WholeImage { .. } => panic!("{name}: whole-image copy must be a range"),
            }
        }
    }
}
