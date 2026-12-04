//! Endgame Gear OP1 8k v2 (wired). Offsets, encodings and timings from the official
//! OP1 8k v2 Configuration Tool v1.00 (firmware 1.04). Not tested on hardware.
//! The tool is built on the OP1 8k tool (same `a0 11` whole-image write), but the sensor
//! settings follow the OP1w 4k v2 (LOD 0.7–1.7 mm, glass-mode LOD, angle tuning, CPI 10–30000).

use std::time::Duration;

use crate::model::*;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

pub static MODEL: Model = Model {
    key: "op1-8k-v2",
    name: "Endgame Gear OP1 8k v2",
    tested_firmware: &[],
    interfaces: &[Interface { product_id: 0x1978, link: Link::Wired }],
    protocol: PROTOCOL,
    layout: LAYOUT,
};

/// Shared with the XM2 8k v2: both tools decode the same bytes the same way.
pub const PROTOCOL: Protocol = Protocol {
    reports_status: true,
    // The tool reads only bytes 17 and 18. The PID position is taken from the OP1 8k.
    info: InfoQuery { op: 0x02, firmware: (18, 17), product_id: Some(22) },
    battery: None,
    read_settle: Timing::same(ms(80)),
    // The tool re-encodes bytes 16..=130 and sends zeros everywhere else, also at 17..=20.
    // It reads the status after the write and retries twice, waiting 50 ms longer each time.
    write: WriteMethod::WholeImage { report_id: 0xA0, op: 0x11, report_len: 1041, copy: Span::Range(16, 115) },
    write_settle: Timing::same(ms(300)),
    reset_settle: Timing::same(ms(1100)),
};

pub const LAYOUT: Layout = Layout {
    image_len: 1038,
    polling: Choices {
        at: 21,
        options: &[(8, "1000", "1000 Hz"), (4, "2000", "2000 Hz"), (2, "4000", "4000 Hz"), (1, "8000", "8000 Hz")],
    },
    cpi: CpiLayout {
        table: 51,
        levels: 4,
        count: 30,
        active: Some(29),
        min: 10,
        max: 30000,
        steps: &[(10000, 10), (30000, 50)],
        round_to_nearest: true,
    },
    lod: LodLayout {
        at: 25,
        options: &[
            (0, "0.7"),
            (1, "0.8"),
            (2, "0.9"),
            (3, "1.0"),
            (4, "1.1"),
            (5, "1.2"),
            (6, "1.3"),
            (7, "1.4"),
            (8, "1.5"),
            (9, "1.6"),
            (10, "1.7"),
        ],
    },
    // Unlike the OP1w 4k v2, glass mode does not change byte 24.
    glass_mode: Some(GlassMode { at: 127, lod_options: Some(&[(1, "1.0"), (2, "2.0")]), forces_on: None }),
    toggles: &[
        (Toggle::AngleSnapping, Location::Byte(26)),
        (Toggle::RippleControl, Location::Byte(27)),
        (Toggle::LiftoffLed, Location::Byte(24)),
        (Toggle::MotionSync, Location::Byte(28)),
        (Toggle::Slamclick, Location::Bit(22, 0x01)),
        (Toggle::MotionJitterFilter, Location::Bit(22, 0x10)),
        (Toggle::MulticlickUnlocked, Location::Byte(130)),
    ],
    angle_tuning: Some(128),
    timers: &[],
    buttons: ButtonLayout {
        table: 71,
        entry_len: 7,
        action_at: 0,
        filter_at: 6,
        // Same order as the OP1 8k: forward before back. The tool offers no mapping for slot 5.
        slots: &[
            Slot { key: "left", label: "Left", filter: FilterKind::MulticlickOrSpdt },
            Slot { key: "right", label: "Right", filter: FilterKind::MulticlickOrSpdt },
            Slot { key: "middle", label: "Middle", filter: FilterKind::Multiclick },
            Slot { key: "forward", label: "Forward", filter: FilterKind::Multiclick },
            Slot { key: "back", label: "Back", filter: FilterKind::Multiclick },
            Slot { key: "cpi-button", label: "CPI button", filter: FilterKind::None },
            Slot { key: "wheel-up", label: "Wheel up", filter: FilterKind::None },
            Slot { key: "wheel-down", label: "Wheel down", filter: FilterKind::None },
        ],
        actions: &[
            ("left", 0x00, 0x01, 0),
            ("right", 0x00, 0x02, 0),
            ("middle", 0x00, 0x04, 0),
            ("back", 0x00, 0x08, 0),
            ("forward", 0x00, 0x10, 0),
            ("wheel-up", 0x01, 0x01, 0),
            ("wheel-down", 0x01, 0xFF, 0),
            ("cpi-loop", 0x09, 0xF1, 0),
            ("browser", 0x18, 0x96, 1),
            ("explorer", 0x18, 0x94, 1),
            ("play-pause", 0x20, 0xCD, 0),
            ("next", 0x20, 0xB5, 0),
            ("previous", 0x20, 0xB6, 0),
            ("mute", 0x20, 0xE2, 0),
            ("volume-up", 0x20, 0xE9, 0),
            ("volume-down", 0x20, 0xEA, 0),
        ],
    },
    // The v2 tool keeps 8000 Hz selectable with motion sync on.
    polling_without_motion_sync: None,
    wired_polling: None,
    // The encoder never sets bytes 17..=20, and it builds byte 22 from its two checkboxes.
    rebuilt: &[(17, 0), (18, 0), (19, 0), (20, 0), (22, 0x11)],
};
