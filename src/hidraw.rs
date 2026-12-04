use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Vendor usage page `0xFF01` as it appears in a report descriptor.
const VENDOR_PAGE_ITEM: [u8; 3] = [0x06, 0x01, 0xFF];

pub struct HidrawInfo {
    pub node: PathBuf,
    pub sysfs: PathBuf,
    pub product_id: u16,
}

pub fn find(vendor_id: u16, product_ids: &[u16]) -> Result<Vec<HidrawInfo>> {
    let mut found = Vec::new();
    for entry in fs::read_dir("/sys/class/hidraw").context("reading /sys/class/hidraw")? {
        let entry = entry?;
        let sysfs = entry.path().join("device");
        let Ok(uevent) = fs::read_to_string(sysfs.join("uevent")) else { continue };
        let Some((vid, pid)) = parse_hid_id(&uevent) else { continue };
        if vid != vendor_id || !product_ids.contains(&pid) {
            continue;
        }
        let descriptor = fs::read(sysfs.join("report_descriptor")).unwrap_or_default();
        if !descriptor.windows(3).any(|w| w == VENDOR_PAGE_ITEM) {
            continue;
        }
        found.push(HidrawInfo {
            node: Path::new("/dev").join(entry.file_name()),
            sysfs,
            product_id: pid,
        });
    }
    Ok(found)
}

/// Parses `HID_ID=0003:00003367:00001970`.
fn parse_hid_id(uevent: &str) -> Option<(u16, u16)> {
    let id = uevent.lines().find_map(|l| l.strip_prefix("HID_ID="))?;
    let mut parts = id.split(':').skip(1);
    let vid = u32::from_str_radix(parts.next()?, 16).ok()?;
    let pid = u32::from_str_radix(parts.next()?, 16).ok()?;
    Some((vid as u16, pid as u16))
}

pub struct Hidraw {
    file: File,
}

impl Hidraw {
    pub fn open(node: &Path) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(node)
            .with_context(|| format!("opening {} (missing udev rule?)", node.display()))?;
        Ok(Self { file })
    }

    /// `data[0]` is the report ID.
    pub fn send_feature(&self, data: &[u8]) -> Result<()> {
        let request = feature_ioctl(0x06, data.len());
        let ret = unsafe { libc::ioctl(self.file.as_raw_fd(), request, data.as_ptr()) };
        if ret < 0 {
            return Err(io::Error::last_os_error()).context("HIDIOCSFEATURE");
        }
        Ok(())
    }

    /// `buf[0]` must hold the report ID; returns the number of bytes read.
    pub fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
        let request = feature_ioctl(0x07, buf.len());
        let ret = unsafe { libc::ioctl(self.file.as_raw_fd(), request, buf.as_mut_ptr()) };
        if ret < 0 {
            return Err(io::Error::last_os_error()).context("HIDIOCGFEATURE");
        }
        Ok(ret as usize)
    }
}

/// `_IOC(_IOC_READ | _IOC_WRITE, 'H', nr, len)`
/// `libc::Ioctl` is `c_ulong` on glibc and `c_int` on musl; the cast keeps the bit pattern.
fn feature_ioctl(nr: u32, len: usize) -> libc::Ioctl {
    ((3 << 30) | ((len as u32) << 16) | ((b'H' as u32) << 8) | nr) as libc::Ioctl
}
