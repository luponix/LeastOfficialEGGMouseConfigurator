//! Endgame Gear OP1w 4k (version 1), through the 4k dongle or the USB cable.
//! Offsets, write sections and timings from the official OP1w 4k Configuration Tool v1.04
//! (firmware 1.10); see PROTOCOL.md. Not tested on hardware.
//!
//! The dongle has the same product ID as the OP1w 4k v2 and XM2w 4k dongles (0x1970). The mouse
//! behind it reports its cable product ID in the `a1 0e` answer, which tells the models apart.

use std::time::Duration;

use crate::model::*;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

pub static MODEL: Model = Model {
    key: "op1w-4k",
    name: "Endgame Gear OP1w 4k",
    tested_firmware: &[],
    // The official tool tries the cable first.
    interfaces: &[
        Interface { product_id: 0x1972, link: Link::Wired },
        Interface { product_id: 0x1970, link: Link::Dongle },
    ],
    protocol: PROTOCOL,
    layout: LAYOUT,
};

/// Shared with the XM2w 4k, whose official tool differs only in the cable product ID.
pub const PROTOCOL: Protocol = Protocol {
    reports_status: true,
    // Firmware is the u16 at bytes 23..24 (LE), printed as hex: byte 24 major, byte 23 minor.
    info: InfoQuery { op: 0x0E, firmware: (24, 23), product_id: Some(18) },
    // The official tool reads only the percentage from `a1 b4`.
    battery: Some(BatteryQuery { op: 0xB4, voltage: None }),
    read_settle: Timing { dongle: ms(400), wired: ms(110) },
    write: WriteMethod::Sections(&SECTIONS),
    write_settle: Timing { dongle: ms(880), wired: ms(500) },
    reset_settle: Timing { dongle: ms(1080), wired: ms(800) },
};

pub const LAYOUT: Layout = Layout {
    image_len: 1038,
    // Over the cable the official tool locks the polling selection at 1000 Hz and writes 0x08.
    polling: Choices {
        at: 21,
        options: &[(0x08, "1000", "1000 Hz"), (0x04, "2000", "2000 Hz"), (0x02, "4000", "4000 Hz")],
    },
    cpi: CpiLayout {
        table: 51,
        levels: 4,
        count: 30,
        // Byte 29 goes out in the sensor section, but the official tool only passes it through.
        active: None,
        min: 50,
        max: 26000,
        steps: &[(26000, 50)],
        round_to_nearest: true,
    },
    lod: LodLayout { at: 25, options: &[(1, "1.0"), (2, "2.0")] },
    glass_mode: None,
    toggles: &[
        (Toggle::AngleSnapping, Location::Byte(26)),
        (Toggle::RippleControl, Location::Byte(27)),
        (Toggle::LiftoffLed, Location::Byte(24)),
        (Toggle::MotionSync, Location::Byte(28)),
        (Toggle::Slamclick, Location::Bit(22, 0x01)),
        (Toggle::MotionJitterFilter, Location::Bit(22, 0x10)),
    ],
    angle_tuning: None,
    timers: &[(Timer::PowerSaving, 20), (Timer::DeepSleep, 19)],
    polling_without_motion_sync: None,
    // The official tool shows 1000 Hz on the cable and writes it on apply.
    wired_polling: Some(0x08),
    // Built from the Slamclick and Motion Jitter Filter checkboxes.
    rebuilt: &[(22, 0x11)],
    buttons: ButtonLayout {
        table: 71,
        entry_len: 7,
        action_at: 0,
        filter_at: 6,
        // Same order as the OP1w 4k v2 (tool defaults: slot 3 = 00 08, slot 4 = 00 10). The official tool offers no mapping for the CPI button (slot 5).
        slots: &[
            Slot { key: "left", label: "Left", filter: FilterKind::MulticlickOrSpdt },
            Slot { key: "right", label: "Right", filter: FilterKind::MulticlickOrSpdt },
            Slot { key: "middle", label: "Middle", filter: FilterKind::Multiclick },
            Slot { key: "back", label: "Back", filter: FilterKind::Multiclick },
            Slot { key: "forward", label: "Forward", filter: FilterKind::Multiclick },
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
};

/// Same order as the official tool sends them.
const SECTIONS: [Section; 3] = [
    // Payload byte 5 is always zero; the v2 sends angle tuning there.
    Section {
        name: "sensor",
        op: 0x14,
        declared_len: 0x1C,
        chunk_len: 28,
        payload: &[
            Span::Byte(23),
            Span::Byte(24),
            Span::Byte(25),
            Span::Byte(26),
            Span::Byte(27),
            Span::Zero,
            Span::Byte(30),
            Span::Byte(29),
            Span::Range(51, 20),
        ],
    },
    // Unlike the v2, the header and the payload agree: 10 bytes, no glass mode byte.
    Section {
        name: "performance",
        op: 0x15,
        declared_len: 0x0A,
        chunk_len: 10,
        payload: &[
            Span::Byte(28),
            Span::Byte(21),
            Span::Byte(22),
            Span::Byte(20),
            Span::Byte(77),
            Span::Byte(84),
            Span::Byte(91),
            Span::Byte(98),
            Span::Byte(105),
            Span::Byte(19),
        ],
    },
    // Two chunks, numbered 1 and 2 in packet byte 6, 100 ms apart.
    Section { name: "buttons", op: 0x16, declared_len: 0x1C, chunk_len: 28, payload: &[Span::Range(71, 56)] },
];
