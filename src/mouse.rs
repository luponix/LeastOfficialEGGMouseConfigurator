use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};

use crate::battery::Battery;
use crate::config::Config;
use crate::hidraw::{self, Hidraw, HidrawInfo};
use crate::model::{Link, MODELS, Model, Span, VENDOR_ID, WriteMethod};
use crate::protocol::{PACKET_LEN, PAYLOAD_OFFSET, Session, command, section_header};

const OP_READ_CONFIG: u8 = 0x12;
const OP_FACTORY_RESET: u8 = 0x13;

pub struct Firmware {
    pub version: String,
    pub product_id: Option<u16>,
}

impl Firmware {
    pub fn is_tested(&self, model: &Model) -> bool {
        model.tested_firmware.contains(&self.version.as_str())
    }
}

pub struct Mouse {
    session: Session,
    interface: HidrawInfo,
    pub model: &'static Model,
    pub link: Link,
}

impl Mouse {
    /// Opens the mouse of model `key`, or the only connected supported mouse when `key` is `None`.
    pub fn open(key: Option<&str>) -> Result<Self> {
        let mut connected = connected()?;
        if let Some(key) = key {
            let model = Model::by_key(key).with_context(|| format!("unknown model {key:?}, expected one of: {}", model_keys()))?;
            connected.retain(|(m, _)| std::ptr::eq(*m, model));
            if connected.is_empty() {
                bail!("no {} found", model.name);
            }
        }
        let (model, interface) = match connected.len() {
            0 => bail!("no supported mouse found (supported: {})", model_keys()),
            1 => connected.remove(0),
            _ => {
                let keys: Vec<_> = connected.iter().map(|(m, _)| m.key).collect();
                bail!("several mice connected, select one with --mouse: {}", keys.join(", "))
            }
        };
        let hid = Hidraw::open(&interface.node)?;
        let link = model.link_of(interface.product_id).unwrap();
        let session = Session::new(hid, link, model.protocol.reports_status);
        Ok(Self { session, interface, model, link })
    }

    /// False once the interface is gone or a preferred one (the cable) appeared; `open` again to
    /// follow the switch.
    pub fn is_preferred(&self) -> bool {
        matches!(preferred_interface(self.model), Ok(Some(info))
            if info.node == self.interface.node && info.product_id == self.interface.product_id)
    }

    pub fn node(&self) -> String {
        self.interface.node.display().to_string()
    }

    /// Firmware of the USB device the config interface belongs to (`bcdDevice`).
    pub fn usb_firmware(&self) -> Option<String> {
        let bcd = fs::read_to_string(self.interface.sysfs.join("../../bcdDevice")).ok()?;
        let bcd = bcd.trim();
        Some(format!("{}.{}", bcd[..2].trim_start_matches('0'), &bcd[2..]))
    }

    pub fn firmware(&self) -> Result<Firmware> {
        let info = &self.model.protocol.info;
        self.session.wake_link()?;
        let r = self.session.query(info.op, Duration::from_millis(100))?;
        let (major, minor) = info.firmware;
        Ok(Firmware {
            version: format!("{:x}.{:02x}", r[major], r[minor]),
            product_id: info.product_id.map(|at| u16::from_le_bytes([r[at], r[at + 1]])),
        })
    }

    /// `None` when the model has no battery.
    pub fn battery(&self) -> Result<Option<Battery>> {
        let Some(query) = &self.model.protocol.battery else { return Ok(None) };
        self.session.wake_link()?;
        let response = self.session.query(query.op, Duration::from_millis(100))?;
        let p = &response[PAYLOAD_OFFSET..];
        let millivolts = query.voltage.as_ref().map(|_| u16::from_le_bytes([p[1], p[2]]));
        Ok(Some(Battery { percent: p[0].min(100), millivolts }))
    }

    pub fn read_config(&self) -> Result<Config> {
        self.session.wake_link()?;
        let mut image = vec![0u8; self.model.layout.image_len];
        self.session
            .exchange(&command(OP_READ_CONFIG), self.model.protocol.read_settle.on(self.link), &mut image)
            .context("reading config")?;
        Ok(Config::from_image(self.model, image))
    }

    /// `Config::check`, plus the rules that depend on how the mouse is connected.
    pub fn check(&self, old: &Config, new: &Config) -> Result<()> {
        new.check()?;
        let layout = &self.model.layout;
        if self.link == Link::Wired
            && let Some(wired) = layout.wired_polling
        {
            let at = layout.polling.at;
            let (from, to) = (old.as_bytes()[at], new.as_bytes()[at]);
            let label = layout.polling.options.iter().find(|o| o.0 == wired).map_or("?", |o| o.2);
            ensure!(
                from == to || to == wired,
                "on the cable, {} polls at {label} only; connect the dongle to change the polling rate",
                self.model.name
            );
        }
        Ok(())
    }

    /// Sends what differs between `old` and `new`. Returns the names of the parts written.
    pub fn write_config(&self, old: &Config, new: &Config) -> Result<Vec<&'static str>> {
        self.check(old, new)?;
        let new = &new.as_written();
        let settle = self.model.protocol.write_settle.on(self.link);
        match self.model.protocol.write {
            WriteMethod::Sections(sections) => {
                let mut written = Vec::new();
                for section in sections {
                    let payload = section.collect(new.as_bytes());
                    if section.collect(old.as_bytes()) == payload {
                        continue;
                    }
                    self.session.wake_link()?;
                    let chunks: Vec<_> = payload.chunks(section.chunk_len).collect();
                    for (index, chunk) in chunks.iter().enumerate() {
                        let mut packet = section_header(section.op, section.declared_len);
                        if chunks.len() > 1 {
                            packet[6] = index as u8 + 1;
                        }
                        packet[PAYLOAD_OFFSET..PAYLOAD_OFFSET + chunk.len()].copy_from_slice(chunk);
                        self.session
                            .exchange(&packet, settle, &mut [0u8; PACKET_LEN])
                            .with_context(|| format!("writing {} section", section.name))?;
                        if chunks.len() > 1 {
                            sleep(Duration::from_millis(100));
                        }
                    }
                    written.push(section.name);
                }
                Ok(written)
            }
            WriteMethod::WholeImage { report_id, op, report_len, copy } => {
                if copy.collect(old.as_bytes()) == copy.collect(new.as_bytes()) {
                    return Ok(Vec::new());
                }
                let report = whole_image_report(report_id, op, report_len, copy, new);
                self.session.send(&report, settle).context("writing config")?;
                Ok(vec!["config"])
            }
        }
    }

    /// Writes the changes, then reads the config back and checks that every byte landed.
    /// Returns the parts written and the config as the mouse now reports it.
    pub fn write_and_verify(&self, old: &Config, new: &Config) -> Result<(Vec<&'static str>, Config)> {
        let written = self.write_config(old, new)?;
        let readback = self.read_config()?;
        let mismatched: Vec<_> = self
            .writable_parts(&new.as_written())
            .into_iter()
            .zip(self.writable_parts(&readback))
            .filter(|(wanted, got)| wanted != got)
            .map(|((name, _), _)| name)
            .collect();
        if !mismatched.is_empty() {
            bail!("wrote {written:?} but the mouse reports different {mismatched:?} values");
        }
        Ok((written, readback))
    }

    /// The bytes the write method sends, by part name.
    fn writable_parts(&self, config: &Config) -> Vec<(&'static str, Vec<u8>)> {
        match self.model.protocol.write {
            WriteMethod::Sections(sections) => {
                sections.iter().map(|s| (s.name, s.collect(config.as_bytes()))).collect()
            }
            WriteMethod::WholeImage { copy, .. } => vec![("config", copy.collect(config.as_bytes()))],
        }
    }

    pub fn factory_reset(&self) -> Result<()> {
        self.session.wake_link()?;
        let settle = self.model.protocol.reset_settle.on(self.link);
        self.session
            .exchange(&command(OP_FACTORY_RESET), settle, &mut [0u8; PACKET_LEN])
            .context("factory reset")
    }
}

/// `[report_id, op, 0…]` with the `copy` part of the image at the same position.
fn whole_image_report(report_id: u8, op: u8, report_len: usize, copy: Span, config: &Config) -> Vec<u8> {
    let mut report = vec![0u8; report_len];
    report[0] = report_id;
    report[1] = op;
    let Span::Range(at, len) = copy else { unreachable!("whole-image copy is a range") };
    report[at..at + len].copy_from_slice(&config.as_bytes()[at..at + len]);
    report
}

/// Connected supported models, in the order of `MODELS`.
pub fn connected_models() -> Result<Vec<&'static Model>> {
    Ok(connected()?.into_iter().map(|(model, _)| model).collect())
}

/// Every connected supported model with its preferred config interface.
fn connected() -> Result<Vec<(&'static Model, HidrawInfo)>> {
    let mut found = Vec::new();
    for model in MODELS {
        if let Some(info) = preferred_interface(model)? {
            found.push((model, info));
        }
    }
    Ok(found)
}

/// Interfaces are listed in order of preference in the model.
fn preferred_interface(model: &Model) -> Result<Option<HidrawInfo>> {
    let product_ids = model.product_ids();
    let mut candidates = hidraw::find(VENDOR_ID, &product_ids)?;
    candidates.retain(|c| !is_shared(c.product_id) || mouse_behind(c) == Some(model.key));
    candidates.sort_by_key(|c| product_ids.iter().position(|&p| p == c.product_id));
    Ok(candidates.into_iter().next())
}

/// Several models come with the same dongle.
fn is_shared(product_id: u16) -> bool {
    MODELS.iter().filter(|m| m.link_of(product_id).is_some()).count() > 1
}

/// The model whose cable product ID the mouse reports through the dongle, as the official tools
/// check it. Answers are kept per interface, because the TUI asks about once a second; a mouse that
/// does not answer (asleep) is asked again next time.
fn mouse_behind(dongle: &HidrawInfo) -> Option<&'static str> {
    static KNOWN: Mutex<Vec<(PathBuf, u16, &'static str)>> = Mutex::new(Vec::new());
    let mut known = KNOWN.lock().unwrap();
    if let Some((.., key)) = known.iter().find(|(node, pid, _)| *node == dongle.node && *pid == dongle.product_id) {
        return Some(key);
    }
    let hid = Hidraw::open(&dongle.node).ok()?;
    let session = Session::new(hid, Link::Dongle, true);
    session.wake_link().ok()?;
    let mut candidates = MODELS.into_iter().filter(|m| m.link_of(dongle.product_id) == Some(Link::Dongle));
    let model = candidates.find(|model| {
        let info = &model.protocol.info;
        let Some(at) = info.product_id else { return false };
        let Ok(answer) = session.query(info.op, Duration::from_millis(100)) else { return false };
        let reported = u16::from_le_bytes([answer[at], answer[at + 1]]);
        model.interfaces.iter().any(|i| i.link == Link::Wired && i.product_id == reported)
    })?;
    known.push((dongle.node.clone(), dongle.product_id, model.key));
    Some(model.key)
}

fn model_keys() -> String {
    MODELS.map(|m| m.key).join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::op1_8k;

    /// Same layout as the official tool: header, zeros, bytes 16..=127, zeros.
    #[test]
    fn op1_8k_write_report_matches_official_tool() {
        let image = include_bytes!("../testdata/op1-8k.bin").to_vec();
        let config = Config::from_image(&op1_8k::MODEL, image.clone());
        let WriteMethod::WholeImage { report_id, op, report_len, copy } = op1_8k::MODEL.protocol.write else {
            panic!()
        };
        let report = whole_image_report(report_id, op, report_len, copy, &config);
        assert_eq!(report.len(), 1041);
        assert_eq!(report[..2], [0xA0, 0x11]);
        assert!(report[2..16].iter().all(|&b| b == 0));
        assert_eq!(report[16..128], image[16..128]);
        assert!(report[128..].iter().all(|&b| b == 0));
    }
}
