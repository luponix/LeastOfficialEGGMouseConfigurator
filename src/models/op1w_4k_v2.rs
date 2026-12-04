//! Endgame Gear OP1w 4k v2, through the 4k dongle or the USB cable.
//! Offsets and write sections: see PROTOCOL.md (official Configuration Tool v1.00, firmware 1.03).

use std::time::Duration;

use crate::model::*;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

pub static MODEL: Model = Model {
    key: "op1w-4k-v2",
    name: "Endgame Gear OP1w 4k v2",
    tested_firmware: &["1.03"],
    // The official tool prefers the cable when both are present.
    interfaces: &[
        Interface { product_id: 0x1984, link: Link::Wired },
        Interface { product_id: 0x1970, link: Link::Dongle },
    ],
    protocol: PROTOCOL,
    layout: LAYOUT,
};

/// The XM2w 4k v2 tool decodes the same bytes; see `xm2w_4k_v2`.
pub const PROTOCOL: Protocol = Protocol {
    reports_status: true,
    // The official tools print the u16 LE at bytes 23..24 in hex: byte 24 major, byte 23 minor.
    info: InfoQuery { op: 0x0E, firmware: (24, 23), product_id: Some(18) },
    battery: Some(BatteryQuery {
        op: 0xB4,
        voltage: Some(VoltageSteps { steps: &BATTERY_STEPS, mv_per_percent_above: 6.7 }),
    }),
    read_settle: Timing::same(ms(350)),
    write: WriteMethod::Sections(&SECTIONS),
    write_settle: Timing { dongle: ms(880), wired: ms(500) },
    reset_settle: Timing { dongle: ms(1080), wired: ms(800) },
};

pub const LAYOUT: Layout = Layout {
    image_len: 1038,
    polling: Choices {
        at: 21,
        options: &[
            (0x02, "4000", "4000 Hz"),
            (0x04, "2000", "2000 Hz"),
            (0x08, "1000", "1000 Hz"),
            (0x80, "1000-power-saving", "1000 Hz (power saving)"),
            (0x40, "125-office", "125 Hz (office mode)"),
        ],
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
    glass_mode: Some(GlassMode { at: 127, lod_options: Some(&[(1, "1.0"), (2, "2.0")]), forces_on: Some(24) }),
    toggles: &[
        (Toggle::AngleSnapping, Location::Byte(26)),
        (Toggle::RippleControl, Location::Byte(27)),
        (Toggle::LiftoffLed, Location::Byte(24)),
        (Toggle::MotionSync, Location::Byte(28)),
        (Toggle::ForceMaxFps, Location::Bit(22, 0x40)),
        (Toggle::Slamclick, Location::Bit(22, 0x01)),
        (Toggle::MulticlickUnlocked, Location::Bit(22, 0x20)),
    ],
    angle_tuning: Some(17),
    timers: &[(Timer::PowerSaving, 20), (Timer::DeepSleep, 19)],
    polling_without_motion_sync: None,
    // The official tool shows 1000 Hz on the cable and writes it on apply.
    wired_polling: Some(0x08),
    // Built from the Slamclick, multiclick-unlock and force-max-fps checkboxes.
    rebuilt: &[(22, 0x61)],
    buttons: ButtonLayout {
        table: 71,
        entry_len: 7,
        action_at: 0,
        filter_at: 6,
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
            Span::Byte(17),
            Span::Byte(30),
            Span::Byte(29),
            Span::Range(51, 20),
        ],
    },
    // The header announces 10 bytes but the official tool sends 11; mirrored exactly.
    Section {
        name: "performance",
        op: 0x15,
        declared_len: 0x0A,
        chunk_len: 11,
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
            Span::Byte(127),
        ],
    },
    Section { name: "buttons", op: 0x16, declared_len: 0x1C, chunk_len: 28, payload: &[Span::Range(71, 56)] },
];

/// (mV, %) where the firmware switches to the next 5 % step, from 1506 logged dongle readings
/// (2026-11-01..03): the midpoint between the highest reading of one step and the lowest of the
/// next. The step ranges never overlapped, so the firmware applies no hysteresis. The 0 % knot
/// rests on a single reading; above 80 % nothing has been logged yet, so the 65–80 % slope
/// (6.7 mV/%) is extrapolated.
const BATTERY_STEPS: [(u16, u8); 17] = [
    (3080, 0),
    (3100, 5),
    (3566, 10),
    (3597, 15),
    (3638, 20),
    (3680, 25),
    (3720, 30),
    (3741, 35),
    (3759, 40),
    (3776, 45),
    (3794, 50),
    (3811, 55),
    (3841, 60),
    (3875, 65),
    (3908, 70),
    (3942, 75),
    (3975, 80),
];
