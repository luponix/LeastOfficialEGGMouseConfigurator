//! Endgame Gear OP1 8k (wired). Offsets, encodings and timings from the official
//! OP1 8k Configuration Tool v1.12 (firmware 1.24); see PROTOCOL.md.

use std::time::Duration;

use crate::model::*;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

pub static MODEL: Model = Model {
    key: "op1-8k",
    name: "Endgame Gear OP1 8k",
    tested_firmware: &["1.24"],
    interfaces: &[Interface { product_id: 0x1964, link: Link::Wired }],
    protocol: PROTOCOL,
    layout: LAYOUT,
};

/// Shared with the XM2 8k, whose official tool differs only in the product ID.
pub const PROTOCOL: Protocol = Protocol {
    reports_status: true,
    info: InfoQuery { op: 0x02, firmware: (18, 17), product_id: Some(22) },
    battery: None,
    read_settle: Timing::same(ms(80)),
    // The official tool decodes and re-encodes bytes 16..=127 and sends zeros everywhere else.
    write: WriteMethod::WholeImage { report_id: 0xA0, op: 0x11, report_len: 1041, copy: Span::Range(16, 112) },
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
        // Byte 29 holds the active level, but the official tool only passes it through.
        active: None,
        min: 50,
        max: 26000,
        steps: &[(26000, 50)],
        round_to_nearest: true,
    },
    lod: LodLayout { at: 25, options: &[(1, "1.0"), (2, "2.0")] },
    // Byte 127 is glass mode, but the official tool hides its checkbox and only passes it through.
    glass_mode: None,
    toggles: &[
        (Toggle::AngleSnapping, Location::Byte(26)),
        (Toggle::RippleControl, Location::Byte(27)),
        (Toggle::MotionSync, Location::Byte(28)),
        (Toggle::Slamclick, Location::Bit(22, 0x01)),
        (Toggle::MotionJitterFilter, Location::Bit(22, 0x10)),
    ],
    angle_tuning: None,
    timers: &[],
    buttons: ButtonLayout {
        table: 71,
        entry_len: 7,
        action_at: 0,
        filter_at: 6,
        // Unlike the OP1w 4k v2, forward comes before back (default mapping read from a real
        // mouse). The official tool offers no mapping for the CPI button (slot 5).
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
    polling_without_motion_sync: Some("8000"),
    wired_polling: None,
    // The encoder never sets bytes 17..=20, and it builds byte 22 from its two checkboxes.
    rebuilt: &[(17, 0), (18, 0), (19, 0), (20, 0), (22, 0x11)],
};
