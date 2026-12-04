//! Endgame Gear XM2w 4k v2, through the 4k dongle or the USB cable. The official XM2w 4k v2
//! Configuration Tool v1.01 (firmware 1.03) is built on the OP1w 4k tool, but decodes and writes
//! the same bytes as the OP1w 4k v2 tool. Not tested on hardware.

use std::time::Duration;

use crate::model::*;
use crate::models::op1w_4k_v2;

pub static MODEL: Model = Model {
    key: "xm2w-4k-v2",
    name: "Endgame Gear XM2w 4k v2",
    tested_firmware: &[],
    interfaces: &[
        Interface { product_id: 0x1982, link: Link::Wired },
        Interface { product_id: 0x1970, link: Link::Dongle },
    ],
    protocol: Protocol {
        // The official tool reads only the percentage from `a1 b4`; the OP1w 4k v2 voltage steps
        // belong to another cell.
        battery: Some(BatteryQuery { op: 0xB4, voltage: None }),
        read_settle: Timing { dongle: Duration::from_millis(400), wired: Duration::from_millis(110) },
        ..op1w_4k_v2::PROTOCOL
    },
    layout: op1w_4k_v2::LAYOUT,
};
