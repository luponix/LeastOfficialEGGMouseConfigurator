use std::fmt;

use anyhow::{Context, Result, bail, ensure};

use crate::action::Action;
use crate::model::{FilterKind, Group, Layout, Location, Model, Slot, Timer, Toggle};

const TIMER_DISABLED: u8 = 0x80;
const TIMER_MAX_MINUTES: u8 = 120;

const SPDT_SAFE: u8 = 0xF0;
const SPDT_SPEED: u8 = 0xF1;
pub const MULTICLICK_MAX: u8 = 25;

const CPI_ENTRY_LEN: usize = 5;

/// Backups start with this line plus the model key; older files are the bare OP1w 4k v2 image.
const BACKUP_MAGIC: &str = "eggconfig backup v1";
/// The same header from before the tool was renamed.
const OLD_BACKUP_MAGIC: &str = "endgame-configurator backup v1";
const LEGACY_BACKUP_MODEL: &str = "op1w-4k-v2";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClickFilter {
    Multiclick(u8),
    SpdtSafe,
    SpdtSpeed,
}

impl ClickFilter {
    pub fn parse(text: &str) -> Result<Self> {
        match text {
            "spdt-safe" => Ok(ClickFilter::SpdtSafe),
            "spdt-speed" => Ok(ClickFilter::SpdtSpeed),
            n => match n.parse::<u8>() {
                Ok(v) if v <= MULTICLICK_MAX => Ok(ClickFilter::Multiclick(v)),
                _ => bail!("expected 0-{MULTICLICK_MAX}, spdt-safe or spdt-speed, got {text:?}"),
            },
        }
    }

    /// Choices for a slot, in the order the UI steps through them.
    pub fn choices(kind: FilterKind) -> Vec<ClickFilter> {
        let mut choices = Vec::new();
        if kind == FilterKind::MulticlickOrSpdt {
            choices.extend([ClickFilter::SpdtSafe, ClickFilter::SpdtSpeed]);
        }
        if kind != FilterKind::None {
            choices.extend((0..=MULTICLICK_MAX).map(ClickFilter::Multiclick));
        }
        choices
    }

    fn from_byte(b: u8) -> Self {
        match b {
            SPDT_SAFE => ClickFilter::SpdtSafe,
            SPDT_SPEED => ClickFilter::SpdtSpeed,
            v => ClickFilter::Multiclick(v),
        }
    }

    fn byte(self) -> u8 {
        match self {
            ClickFilter::SpdtSafe => SPDT_SAFE,
            ClickFilter::SpdtSpeed => SPDT_SPEED,
            ClickFilter::Multiclick(v) => v,
        }
    }
}

impl fmt::Display for ClickFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClickFilter::Multiclick(v) => write!(f, "multiclick filter {v}"),
            ClickFilter::SpdtSafe => write!(f, "SPDT safe"),
            ClickFilter::SpdtSpeed => write!(f, "SPDT speed"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cpi {
    pub x: u16,
    pub y: u16,
}

/// The config image as the mouse returns it (report ID and status included). Bytes this tool
/// does not understand are kept as they are.
#[derive(Clone)]
pub struct Config {
    model: &'static Model,
    image: Vec<u8>,
}

impl PartialEq for Config {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.model, other.model) && self.image == other.image
    }
}

impl Config {
    pub fn from_image(model: &'static Model, image: Vec<u8>) -> Self {
        assert_eq!(image.len(), model.layout.image_len);
        Self { model, image }
    }

    pub fn model(&self) -> &'static Model {
        self.model
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.image
    }

    /// The config as the official tool would write it: rebuilt bytes keep only their known bits.
    pub fn as_written(&self) -> Config {
        let mut written = self.clone();
        for &(at, keep) in self.layout().rebuilt {
            written.image[at] &= keep;
        }
        written
    }

    pub fn to_backup(&self) -> Vec<u8> {
        let mut out = format!("{BACKUP_MAGIC} {}\n", self.model.key).into_bytes();
        out.extend_from_slice(&self.image);
        out
    }

    pub fn from_backup(bytes: Vec<u8>) -> Result<Self> {
        let header = bytes.strip_prefix(BACKUP_MAGIC.as_bytes()).or_else(|| bytes.strip_prefix(OLD_BACKUP_MAGIC.as_bytes()));
        let (key, image) = match header {
            Some(rest) => {
                let newline = rest.iter().position(|&b| b == b'\n').context("backup header has no end")?;
                let key = std::str::from_utf8(&rest[..newline]).context("backup header is not text")?.trim();
                (key.to_string(), rest[newline + 1..].to_vec())
            }
            None => (LEGACY_BACKUP_MODEL.to_string(), bytes),
        };
        let model = Model::by_key(&key).with_context(|| format!("backup is for unknown model {key:?}"))?;
        let len = model.layout.image_len;
        ensure!(image.len() == len, "{} backup must hold {len} bytes, got {}", model.name, image.len());
        ensure!(image[0] == 0xA1, "file does not look like a config backup");
        Ok(Self { model, image })
    }

    fn layout(&self) -> &'static Layout {
        &self.model.layout
    }

    pub fn polling_rate(&self) -> Option<&'static str> {
        let polling = &self.layout().polling;
        let byte = self.image[polling.at];
        polling.options.iter().find(|o| o.0 == byte).map(|o| o.2)
    }

    /// CLI keys of the polling rates, in menu order.
    pub fn polling_keys(&self) -> impl Iterator<Item = &'static str> {
        self.layout().polling.options.iter().map(|o| o.1)
    }

    pub fn polling_key(&self) -> Option<&'static str> {
        let polling = &self.layout().polling;
        polling.options.iter().find(|o| o.0 == self.image[polling.at]).map(|o| o.1)
    }

    pub fn set_polling_rate(&mut self, key: &str) -> Result<()> {
        let polling = &self.layout().polling;
        match polling.options.iter().find(|o| o.1 == key) {
            Some(option) => self.image[polling.at] = option.0,
            None => bail!("polling rate must be one of: {}", self.polling_keys().collect::<Vec<_>>().join(", ")),
        }
        Ok(())
    }

    pub fn cpi_levels(&self) -> usize {
        self.layout().cpi.levels
    }

    pub fn cpi_count(&self) -> u8 {
        self.image[self.layout().cpi.count]
    }

    pub fn set_cpi_count(&mut self, count: u8) -> Result<()> {
        let levels = self.cpi_levels();
        ensure!((1..=levels as u8).contains(&count), "CPI level count must be 1-{levels}");
        let at = self.layout().cpi.count;
        self.image[at] = count;
        if let Some(active) = self.layout().cpi.active
            && self.image[active] >= count
        {
            self.image[active] = 0;
        }
        Ok(())
    }

    /// 0-based. `None` when the model does not store an active level.
    pub fn active_cpi(&self) -> Option<u8> {
        self.layout().cpi.active.map(|at| self.image[at])
    }

    pub fn set_active_cpi(&mut self, level: u8) -> Result<()> {
        let at = self.layout().cpi.active.with_context(|| format!("{} has no active CPI setting", self.model.name))?;
        ensure!(level < self.cpi_count(), "level {} is not enabled (CPI levels: {})", level + 1, self.cpi_count());
        self.image[at] = level;
        Ok(())
    }

    pub fn cpi(&self, level: usize) -> Cpi {
        let o = self.layout().cpi.table + level * CPI_ENTRY_LEN;
        let r = &self.image;
        Cpi { x: u16::from_le_bytes([r[o + 1], r[o + 2]]), y: u16::from_le_bytes([r[o + 3], r[o + 4]]) }
    }

    pub fn set_cpi(&mut self, level: usize, cpi: Cpi) -> Result<()> {
        let levels = self.cpi_levels();
        ensure!(level < levels, "CPI level must be 1-{levels}");
        let cpi = Cpi { x: self.snap_cpi(cpi.x)?, y: self.snap_cpi(cpi.y)? };
        let o = self.layout().cpi.table + level * CPI_ENTRY_LEN;
        self.image[o] = (cpi.x != cpi.y) as u8;
        self.image[o + 1..o + 3].copy_from_slice(&cpi.x.to_le_bytes());
        self.image[o + 3..o + 5].copy_from_slice(&cpi.y.to_le_bytes());
        Ok(())
    }

    /// Rounds to the model's step the way its official tool does.
    fn snap_cpi(&self, cpi: u16) -> Result<u16> {
        let layout = &self.layout().cpi;
        ensure!((layout.min..=layout.max).contains(&cpi), "CPI must be {}-{}, got {cpi}", layout.min, layout.max);
        let step = layout.step_at(cpi);
        let half = if layout.round_to_nearest { step / 2 } else { 0 };
        Ok(((cpi + half) / step * step).clamp(layout.min, layout.max))
    }

    /// Combinations the firmware does not accept. Checked before every write.
    pub fn check(&self) -> Result<()> {
        if let Some(key) = self.layout().polling_without_motion_sync {
            ensure!(
                !(self.polling_key() == Some(key) && self.toggle(Toggle::MotionSync) == Some(true)),
                "{} does not support motion sync at {key} Hz",
                self.model.name
            );
        }
        Ok(())
    }

    pub fn glass_mode(&self) -> Option<bool> {
        self.layout().glass_mode.as_ref().map(|g| self.image[g.at] != 0)
    }

    /// When glass mode has its own lift-off distances, the nearest one is chosen (ties go up,
    /// which is what the official OP1w tool does).
    pub fn set_glass_mode(&mut self, on: bool) -> Result<()> {
        let glass = self.layout().glass_mode.as_ref().with_context(|| format!("{} has no glass mode", self.model.name))?;
        if Some(on) == self.glass_mode() {
            return Ok(());
        }
        let current_mm = self.lod_mm_value();
        self.image[glass.at] = on as u8;
        if glass.lod_options.is_some()
            && let Some(mm) = current_mm
        {
            let nearest = self
                .lod_options()
                .iter()
                .min_by(|a, b| {
                    let distance = |o: &(u8, &str)| (o.1.parse::<f32>().unwrap() - mm).abs();
                    distance(a).total_cmp(&distance(b)).then(b.0.cmp(&a.0))
                })
                .unwrap();
            let at = self.layout().lod.at;
            self.image[at] = nearest.0;
        }
        if on && let Some(at) = glass.forces_on {
            self.image[at] = 1;
        }
        Ok(())
    }

    /// Lift-off distances selectable in the current mode: (byte, mm).
    pub fn lod_options(&self) -> &'static [(u8, &'static str)] {
        match &self.layout().glass_mode {
            Some(glass) if self.glass_mode() == Some(true) => glass.lod_options.unwrap_or(self.layout().lod.options),
            _ => self.layout().lod.options,
        }
    }

    fn lod_mm_value(&self) -> Option<f32> {
        let byte = self.image[self.layout().lod.at];
        self.lod_options().iter().find(|o| o.0 == byte).map(|o| o.1.parse().unwrap())
    }

    pub fn lod_mm(&self) -> String {
        let byte = self.image[self.layout().lod.at];
        match self.lod_options().iter().find(|o| o.0 == byte) {
            Some((_, mm)) => format!("{mm} mm"),
            None => format!("unknown ({byte:#04x})"),
        }
    }

    pub fn set_lod_mm(&mut self, mm: &str) -> Result<()> {
        let mm = mm.trim_end_matches("mm").trim();
        let options = self.lod_options();
        let at = self.layout().lod.at;
        match options.iter().find(|o| o.1 == mm) {
            Some(option) => self.image[at] = option.0,
            None => {
                let mode = if self.glass_mode() == Some(true) { " in glass mode" } else { "" };
                bail!("LOD must be one of {}{mode}", options.iter().map(|o| o.1).collect::<Vec<_>>().join(", "))
            }
        }
        Ok(())
    }

    pub fn angle_tuning(&self) -> Option<i8> {
        self.layout().angle_tuning.map(|at| self.image[at] as i8)
    }

    pub fn set_angle_tuning(&mut self, value: i8) -> Result<()> {
        let at = self.layout().angle_tuning.with_context(|| format!("{} has no angle tuning", self.model.name))?;
        ensure!(value != i8::MIN, "angle tuning must be -127..127");
        self.image[at] = value as u8;
        Ok(())
    }

    /// The toggles this model has, in display order.
    pub fn toggles(&self) -> impl Iterator<Item = Toggle> {
        self.layout().toggles.iter().map(|t| t.0)
    }

    fn toggle_location(&self, toggle: Toggle) -> Option<Location> {
        self.layout().toggles.iter().find(|t| t.0 == toggle).map(|t| t.1)
    }

    pub fn toggle(&self, toggle: Toggle) -> Option<bool> {
        self.toggle_location(toggle).map(|location| match location {
            Location::Byte(at) => self.image[at] != 0,
            Location::Bit(at, mask) => self.image[at] & mask != 0,
        })
    }

    pub fn set_toggle(&mut self, toggle: Toggle, on: bool) -> Result<()> {
        let location = self
            .toggle_location(toggle)
            .with_context(|| format!("{} has no setting {:?}", self.model.name, toggle.label()))?;
        match location {
            Location::Byte(at) => self.image[at] = on as u8,
            Location::Bit(at, mask) if on => self.image[at] |= mask,
            Location::Bit(at, mask) => self.image[at] &= !mask,
        }
        Ok(())
    }

    pub fn timers(&self) -> impl Iterator<Item = Timer> {
        self.layout().timers.iter().map(|t| t.0)
    }

    fn timer_at(&self, timer: Timer) -> Result<usize> {
        let found = self.layout().timers.iter().find(|t| t.0 == timer);
        found.map(|t| t.1).with_context(|| format!("{} has no {} timer", self.model.name, timer.label()))
    }

    /// `None` = disabled, otherwise minutes of inactivity. The timer must exist on the model.
    pub fn timer(&self, timer: Timer) -> Option<u8> {
        let b = self.image[self.timer_at(timer).unwrap()];
        (b & TIMER_DISABLED == 0).then_some(b & 0x7F)
    }

    /// Minutes kept in the byte even while the timer is disabled.
    pub fn stored_timer_minutes(&self, timer: Timer) -> u8 {
        (self.image[self.timer_at(timer).unwrap()] & 0x7F).clamp(1, TIMER_MAX_MINUTES)
    }

    /// Disabling keeps the stored minutes, as the official tool does.
    pub fn set_timer(&mut self, timer: Timer, minutes: Option<u8>) -> Result<()> {
        let at = self.timer_at(timer)?;
        self.image[at] = match minutes {
            Some(m) => {
                ensure!((1..=TIMER_MAX_MINUTES).contains(&m), "minutes must be 1-{TIMER_MAX_MINUTES}");
                m
            }
            None => self.image[at] | TIMER_DISABLED,
        };
        Ok(())
    }

    pub fn slots(&self) -> &'static [Slot] {
        self.layout().buttons.slots
    }

    pub fn slot_index(&self, key: &str) -> Result<usize> {
        match self.slots().iter().position(|s| s.key == key) {
            Some(index) => Ok(index),
            None => {
                let keys: Vec<_> = self.slots().iter().map(|s| s.key).collect();
                bail!("unknown button {key:?}, expected one of: {}", keys.join(", "))
            }
        }
    }

    fn slot_offset(&self, slot: usize) -> usize {
        let buttons = &self.layout().buttons;
        buttons.table + slot * buttons.entry_len
    }

    pub fn action(&self, slot: usize) -> Action {
        let buttons = &self.layout().buttons;
        let o = self.slot_offset(slot) + buttons.action_at;
        Action::decode(self.image[o..o + 6].try_into().unwrap(), buttons)
    }

    pub fn set_action(&mut self, slot: usize, action: Action) {
        let buttons = &self.layout().buttons;
        let o = self.slot_offset(slot) + buttons.action_at;
        self.image[o..o + 6].copy_from_slice(&action.encode(buttons));
    }

    pub fn parse_action(&self, text: &str) -> Result<Action> {
        Action::parse(text, &self.layout().buttons)
    }

    pub fn action_presets(&self) -> Vec<Action> {
        Action::presets(&self.layout().buttons).collect()
    }

    pub fn click_filter(&self, slot: usize) -> Option<ClickFilter> {
        let o = self.slot_offset(slot) + self.layout().buttons.filter_at;
        (self.slots()[slot].filter != FilterKind::None).then(|| ClickFilter::from_byte(self.image[o]))
    }

    pub fn set_click_filter(&mut self, slot: usize, filter: ClickFilter) -> Result<()> {
        let s = &self.slots()[slot];
        ensure!(ClickFilter::choices(s.filter).contains(&filter), "{} does not support {filter}", s.label);
        let o = self.slot_offset(slot) + self.layout().buttons.filter_at;
        self.image[o] = filter.byte();
        Ok(())
    }
}

impl fmt::Display for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let on = |b: bool| if b { "on" } else { "off" };
        let row = |f: &mut fmt::Formatter<'_>, label: &str, value: &str| writeln!(f, "  {:<28}{value}", format!("{label}:"));
        let toggles = |f: &mut fmt::Formatter<'_>, group: Group| {
            for toggle in self.toggles().filter(|t| t.group() == group) {
                row(f, toggle.label(), on(self.toggle(toggle).unwrap()))?;
            }
            Ok(())
        };

        writeln!(f, "Sensor")?;
        for level in 0..self.cpi_levels() {
            let cpi = self.cpi(level);
            let value = if cpi.x == cpi.y { cpi.x.to_string() } else { format!("X {} / Y {}", cpi.x, cpi.y) };
            let marks = match (level < self.cpi_count() as usize, self.active_cpi() == Some(level as u8)) {
                (true, true) => " (active)",
                (true, false) => "",
                (false, _) => " (disabled)",
            };
            row(f, &format!("CPI {}", level + 1), &format!("{value}{marks}"))?;
        }
        row(f, "Lift-off distance", &self.lod_mm())?;
        if let Some(glass) = self.glass_mode() {
            row(f, "Glass mode", on(glass))?;
        }
        toggles(f, Group::Sensor)?;
        if let Some(angle) = self.angle_tuning() {
            row(f, "Angle tuning", &angle.to_string())?;
        }

        writeln!(f, "Performance")?;
        let polling = self.polling_rate().map_or_else(
            || format!("unknown ({:#04x})", self.image[self.layout().polling.at]),
            str::to_string,
        );
        row(f, "Polling rate", &polling)?;
        toggles(f, Group::Performance)?;

        if self.timers().next().is_some() {
            writeln!(f, "Power")?;
            for timer in self.timers() {
                let value = self.timer(timer).map_or("off".to_string(), |m| format!("after {m} min"));
                row(f, timer.label(), &value)?;
            }
        }

        writeln!(f, "Buttons")?;
        for (index, slot) in self.slots().iter().enumerate() {
            let filter = self.click_filter(index).map_or(String::new(), |c| format!("  [{c}]"));
            row(f, slot.key, &format!("{}{filter}", self.action(index)))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Section;
    use crate::model::WriteMethod;
    use crate::models::{op1_8k, op1w_4k_v2};

    /// Config read from a real OP1w 4k v2 on 2026-12-04.
    const OP1W_IMAGE: &[u8] = include_bytes!("../testdata/op1w-4k-v2.bin");

    fn op1w() -> Config {
        Config::from_image(&op1w_4k_v2::MODEL, OP1W_IMAGE.to_vec())
    }

    fn sections(config: &Config) -> Vec<Vec<u8>> {
        let WriteMethod::Sections(sections) = config.model().protocol.write else { panic!() };
        sections.iter().map(|s: &Section| s.collect(config.as_bytes())).collect()
    }

    /// Byte-exact output of the pre-refactor code for the same image.
    #[test]
    fn op1w_sections_match_hardware_verified_encoding() {
        let s = sections(&op1w());
        assert_eq!(s[0], [
            0x00, 0x01, 0x00, 0x00, 0x00, 0xf8, 0x01, 0x00, 0x00, 0x40, 0x06, 0x40, 0x06, 0x00, 0x20, 0x03, 0x20, 0x03,
            0x00, 0x40, 0x06, 0x40, 0x06, 0x00, 0x80, 0x0c, 0x80, 0x0c
        ]);
        assert_eq!(s[1], [0x01, 0x08, 0x21, 0x01, 0xf0, 0xf0, 0x08, 0x08, 0x08, 0x03, 0x00]);
        assert_eq!(s[2], OP1W_IMAGE[71..127]);
    }

    #[test]
    fn op1w_decodes_live_settings() {
        let c = op1w();
        assert_eq!(c.polling_rate(), Some("1000 Hz"));
        assert_eq!(c.cpi(0), Cpi { x: 1600, y: 1600 });
        assert_eq!(c.lod_mm(), "0.7 mm");
        assert_eq!(c.angle_tuning(), Some(-8));
        assert_eq!(c.toggle(Toggle::MotionSync), Some(true));
        assert_eq!(c.toggle(Toggle::MotionJitterFilter), None);
        assert_eq!(c.timer(Timer::DeepSleep), Some(3));
        assert_eq!(c.click_filter(0), Some(ClickFilter::SpdtSafe));
        assert_eq!(c.action(5).to_string(), "cpi-loop");
    }

    /// Matches the official tool: 1.5 mm and up become 2.0 mm, 2.0 mm goes back to 1.7 mm.
    #[test]
    fn op1w_glass_mode_maps_lod_like_the_official_tool() {
        for (mm, glass_mm) in [("0.7", "1.0"), ("1.4", "1.0"), ("1.5", "2.0"), ("1.7", "2.0")] {
            let mut c = op1w();
            c.set_lod_mm(mm).unwrap();
            c.set_glass_mode(true).unwrap();
            assert_eq!(c.lod_mm(), format!("{glass_mm} mm"), "from {mm}");
            assert_eq!(c.toggle(Toggle::LiftoffLed), Some(true));
        }
        let mut c = op1w();
        c.set_glass_mode(true).unwrap();
        c.set_lod_mm("2.0").unwrap();
        c.set_glass_mode(false).unwrap();
        assert_eq!(c.lod_mm(), "1.7 mm");
        c.set_glass_mode(true).unwrap();
        c.set_lod_mm("1.0").unwrap();
        c.set_glass_mode(false).unwrap();
        assert_eq!(c.lod_mm(), "1.0 mm");
    }

    /// Rounding of the official tool (FUN_00410c10): to the nearest 10 up to 10000, then 50.
    #[test]
    fn op1w_cpi_steps() {
        let mut c = op1w();
        c.set_cpi(0, Cpi { x: 805, y: 12345 }).unwrap();
        assert_eq!(c.cpi(0), Cpi { x: 810, y: 12350 });
        c.set_cpi(0, Cpi { x: 804, y: 12324 }).unwrap();
        assert_eq!(c.cpi(0), Cpi { x: 800, y: 12300 });
        assert!(c.set_cpi(0, Cpi { x: 5, y: 5 }).is_err());
    }

    /// Config read from a real OP1 8k (firmware 1.24) on 2026-12-04.
    const OP1_8K_IMAGE: &[u8] = include_bytes!("../testdata/op1-8k.bin");

    #[test]
    fn op1_8k_decodes_live_settings() {
        let c = Config::from_image(&op1_8k::MODEL, OP1_8K_IMAGE.to_vec());
        assert_eq!(c.polling_rate(), Some("8000 Hz"));
        assert_eq!(c.cpi_count(), 2);
        assert_eq!(c.cpi(0), Cpi { x: 1200, y: 1200 });
        assert_eq!(c.lod_mm(), "2.0 mm");
        assert_eq!(c.glass_mode(), None, "the official tool hides glass mode");
        assert_eq!(c.toggle(Toggle::MotionJitterFilter), Some(true));
        assert_eq!(c.toggle(Toggle::MotionSync), Some(false));
        let actions: Vec<_> = (0..8).map(|i| c.action(i).to_string()).collect();
        let keys: Vec<_> = c.slots().iter().map(|s| s.key).collect();
        assert_eq!(actions, keys[..5].iter().copied().chain(["cpi-loop", "wheel-up", "wheel-down"]).collect::<Vec<_>>());
        assert_eq!(c.click_filter(0), Some(ClickFilter::SpdtSpeed));
        assert!(c.check().is_ok());
    }

    /// Like the official encoder: bytes 17..=20 zero, byte 22 only Slamclick and Motion Jitter Filter.
    #[test]
    fn op1_8k_writes_rebuilt_bytes_like_the_official_tool() {
        let c = Config::from_image(&op1_8k::MODEL, vec![0xFF; op1_8k::MODEL.layout.image_len]);
        let written = c.as_written();
        assert_eq!(written.as_bytes()[17..21], [0, 0, 0, 0]);
        assert_eq!(written.as_bytes()[22], 0x11);
        assert_eq!(written.as_bytes()[21], 0xFF);
    }

    #[test]
    fn op1_8k_rounds_cpi_to_nearest_50_and_rejects_motion_sync_at_8000() {
        let mut c = Config::from_image(&op1_8k::MODEL, vec![0xA1; op1_8k::MODEL.layout.image_len]);
        c.set_cpi(0, Cpi { x: 824, y: 825 }).unwrap();
        assert_eq!(c.cpi(0), Cpi { x: 800, y: 850 });
        c.set_toggle(Toggle::MotionSync, true).unwrap();
        c.set_polling_rate("8000").unwrap();
        assert!(c.check().is_err());
        c.set_polling_rate("4000").unwrap();
        assert!(c.check().is_ok());
    }

    #[test]
    fn unsupported_settings_are_rejected() {
        let mut c = Config::from_image(&op1_8k::MODEL, vec![0xA1; op1_8k::MODEL.layout.image_len]);
        assert!(c.set_angle_tuning(3).is_err());
        assert!(c.set_timer(Timer::DeepSleep, Some(3)).is_err());
        assert!(c.set_active_cpi(0).is_err());
        assert!(c.set_toggle(Toggle::LiftoffLed, true).is_err());
        assert!(c.set_toggle(Toggle::ForceMaxFps, true).is_err());
    }

    #[test]
    fn backup_round_trip_and_legacy_format() {
        let c = op1w();
        assert!(Config::from_backup(c.to_backup()).unwrap() == c);
        assert!(Config::from_backup(OP1W_IMAGE.to_vec()).unwrap() == c);
        let mut old_header = format!("{OLD_BACKUP_MAGIC} op1w-4k-v2\n").into_bytes();
        old_header.extend_from_slice(OP1W_IMAGE);
        assert!(Config::from_backup(old_header).unwrap() == c);
    }
}
