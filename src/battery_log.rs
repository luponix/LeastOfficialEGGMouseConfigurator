//! Collects (voltage, firmware percentage) samples so the firmware's voltage curve can be
//! reconstructed later; its own table is inside the encrypted firmware image.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};

use crate::battery::Battery;
use crate::model::Link;

const HEADER: &str = "unix_time,percent,millivolts,link\n";

pub fn path() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(state.join("eggconfig/battery.csv"))
}

/// The link column matters: on the cable the mouse charges and reads a higher voltage.
pub fn append(battery: &Battery, link: Link) -> Result<()> {
    let path = path().context("neither XDG_STATE_HOME nor HOME is set")?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    if file.metadata()?.len() == 0 {
        file.write_all(HEADER.as_bytes())?;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let link = match link {
        Link::Dongle => "dongle",
        Link::Wired => "cable",
    };
    let millivolts = battery.millivolts.map(|mv| mv.to_string()).unwrap_or_default();
    writeln!(file, "{now},{},{millivolts},{link}", battery.percent)?;
    Ok(())
}
