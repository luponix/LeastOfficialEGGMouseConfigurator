//! Endgame Gear OP1 8k Purple Frost Limited Edition (wired). From the official Purple Frost
//! Configuration Tool v1.11 (firmware 1.25), compared with the OP1 8k tool v1.12: the same
//! commands and offsets, with the differences below. Not tested on hardware.

use std::time::Duration;

use crate::model::*;
use crate::models::op1_8k;

pub static MODEL: Model = Model {
    key: "op1-8k-purple-frost",
    name: "Endgame Gear OP1 8k Purple Frost",
    tested_firmware: &[],
    interfaces: &[Interface { product_id: 0x1976, link: Link::Wired }],
    protocol: Protocol { reset_settle: Timing::same(Duration::from_millis(200)), ..op1_8k::PROTOCOL },
    layout: Layout {
        cpi: CpiLayout { max: 30000, steps: &[(30000, 50)], ..op1_8k::LAYOUT.cpi },
        // 0.7 mm is stored as 0xA7, not as a small index. The tool shows every other byte except 2
        // as 1 mm.
        lod: LodLayout { at: 25, options: &[(0xA7, "0.7"), (1, "1.0"), (2, "2.0")] },
        // The OP1 8k tool hides this checkbox; this one shows it.
        glass_mode: Some(GlassMode { at: 127, lod_options: None, forces_on: None }),
        // Byte 22 is 0 or 1 here; there is no Motion Jitter Filter (bit 0x10 on the OP1 8k).
        toggles: &[
            (Toggle::AngleSnapping, Location::Byte(26)),
            (Toggle::RippleControl, Location::Byte(27)),
            (Toggle::MotionSync, Location::Byte(28)),
            (Toggle::Slamclick, Location::Byte(22)),
        ],
        polling_without_motion_sync: None,
        rebuilt: &[(17, 0), (18, 0), (19, 0), (20, 0), (22, 0x01)],
        ..op1_8k::LAYOUT
    },
};
