//! The feature-report exchange shared by Endgame Gear mice: `SET_FEATURE [a1, op, …]`, wait,
//! then `GET_FEATURE a1` returns `[a1, status, …payload at byte 16…]`.

use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::hidraw::Hidraw;
use crate::model::Link;

pub const REPORT_ID: u8 = 0xA1;
pub const PACKET_LEN: usize = 64;
pub const PAYLOAD_OFFSET: usize = 16;

const STATUS_OK: u8 = 0x01;
/// `0x04` only from the OP1 8k Purple Frost tool, which waits on it like on `0x03`.
const STATUS_BUSY: [u8; 2] = [0x03, 0x04];
/// Seen from the 4k dongle while the mouse slept or was out of range; any command except the
/// link check gets it.
const STATUS_UNREACHABLE: u8 = 0x11;

const OP_LINK_CHECK: u8 = 0x0F;

pub struct Session {
    hid: Hidraw,
    link: Link,
    reports_status: bool,
}

impl Session {
    pub fn new(hid: Hidraw, link: Link, reports_status: bool) -> Self {
        Self { hid, link, reports_status }
    }

    pub fn query(&self, op: u8, settle: Duration) -> Result<[u8; PACKET_LEN]> {
        let mut response = [0u8; PACKET_LEN];
        self.exchange(&command(op), settle, &mut response)
            .with_context(|| format!("command {op:#04x}"))?;
        Ok(response)
    }

    /// Sends `packet`, waits `settle`, then reads the answer into `response`. Retries while busy.
    pub fn exchange(&self, packet: &[u8], settle: Duration, response: &mut [u8]) -> Result<()> {
        self.hid.send_feature(packet)?;
        sleep(settle);

        let mut status = self.read_status(response)?;
        if !self.reports_status {
            return Ok(());
        }
        let mut backoff = Duration::ZERO;
        for _ in 0..2 {
            if !STATUS_BUSY.contains(&status) {
                break;
            }
            backoff += Duration::from_millis(200);
            sleep(backoff);
            status = self.read_status(response)?;
        }
        if status == STATUS_UNREACHABLE {
            bail!("the mouse does not answer through the dongle; move or click it to wake it up, then try again");
        }
        if status != STATUS_OK {
            bail!("device returned status {status:#04x} for command {:#04x}", packet[1]);
        }
        Ok(())
    }

    /// Sends a report that has no answer, then waits `settle`.
    pub fn send(&self, report: &[u8], settle: Duration) -> Result<()> {
        self.hid.send_feature(report)?;
        sleep(settle);
        Ok(())
    }

    /// The official tool sends `0f 01` (falling back to `0f 0f`) before talking to the mouse
    /// through the dongle.
    pub fn wake_link(&self) -> Result<()> {
        if self.link == Link::Wired {
            return Ok(());
        }
        for sub in [0x01, 0x0F] {
            let mut packet = command(OP_LINK_CHECK);
            packet[2] = sub;
            if self.exchange(&packet, Duration::from_millis(300), &mut [0u8; PACKET_LEN]).is_ok() {
                return Ok(());
            }
        }
        bail!("mouse does not answer through the dongle (switched off or asleep?)")
    }

    fn read_status(&self, response: &mut [u8]) -> Result<u8> {
        response.fill(0);
        response[0] = REPORT_ID;
        self.hid.get_feature(response)?;
        Ok(response[1])
    }
}

pub fn command(op: u8) -> [u8; PACKET_LEN] {
    let mut packet = [0u8; PACKET_LEN];
    packet[0] = REPORT_ID;
    packet[1] = op;
    packet
}

pub fn section_header(op: u8, length: u8) -> [u8; PACKET_LEN] {
    let mut packet = command(op);
    packet[2] = 0x0F;
    packet[3] = length;
    packet
}
