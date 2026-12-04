# Endgame Gear OP1w 4k v2 — HID protocol notes

Source: static analysis of the official `Endgame Gear OP1w 4k v2 Configuration Tool v1.00.exe`
(sha256 `d5e5e314…9538`, from github.com/EndgameGear/OP1w-4k-v2 release `Firmware_1.03`),
cross-checked with read-only queries against a real dongle on 2026-11-01.

Status legend: **✔** confirmed on hardware · **◐** from decompilation only · **?** unresolved

## Transport

| Device | VID:PID | Notes |
|---|---|---|
| 4k dongle ("HS Dongle") | `3367:1970` | ✔ config on the interface with usage page `0xFF01`, usage `2` |
| Mouse (USB-C cable) | `3367:1984` | ◐ PID reported by `a1 0e`; the tool also supports wired mode |

All traffic is HID **feature reports**, report ID `0xA1`, 64 bytes including the report ID:

1. `SET_FEATURE` `[a1, op, …]` (64 bytes)
2. wait (the tool sleeps 100–350 ms; `0x12` uses 350 ms)
3. `GET_FEATURE` report `a1` → `[a1, status, …payload at byte 16…]`

Status `0x01` = OK, `0x03` = busy (retry after +200 ms), `0x08` = not paired / mouse unreachable (◐),
`0x11` = mouse asleep or out of range (✔ seen 2026-12-04: every command except `0f 01` got it until the mouse was moved).
On Linux: `HIDIOCSFEATURE`/`HIDIOCGFEATURE` on `/dev/hidrawN`.

## Commands

| Op (bytes 1–3) | Meaning | Status |
|---|---|---|
| `0d` | Dongle info (version, its own VID/PID) | ✔ |
| `0e` | Mouse info: payload `[0..1]` VID, `[2..3]` PID `0x1984`, `[7..8]` fw u16 LE `0x0103` printed in hex → "1.03" (bytes 23/24 of the report) | ✔ |
| `b4` | Battery: payload `[0]` percent (cap 100), `[1..2]` LE ≈ mV | ✔ |
| `12` | Read config: 1040-byte report, payload = config image (see below) | ✔ |
| `14 0f 1c` | Write sensor/CPI section (28 bytes), settle 880 ms (dongle) / 500 ms (cable) | ✔ |
| `15 0f 0a` | Write performance section (11 bytes) | ✔ |
| `16 0f 1c` + byte 6 = chunk 1/2 | Write button section (2 × 28 bytes) | ✔ |
| `13` | Factory reset | ◐ |
| `0f 01` / `0f 0f` | Sent before commands in dongle mode (wake/link check), answers status 01 | ✔ |
| `70` | Pair dongle ("Hold LMB, RMB and MMB for 3 seconds") | ◐ |
| `71` | Pair default | ◐ |
| `72` | Get pair data (16 bytes) | ◐ |
| `02` | Not used by this tool; answers like the wired 8k tools (fw 1.01) | ✔ |

## Config image (`a1 12` response, absolute byte index `R`)

| R | Setting | Encoding | Example |
|---|---|---|---|
| 17 | Sensor Angle Tuning | int8, slider range −127…127, default 0 (unit unconfirmed, likely degrees) | `f8` = −8 |
| 19 | Deep Sleep | bit7 = disabled, bits0–6 = minutes (1–120) | `03` = on, 3 min |
| 20 | Power Saving | bit7 = disabled, bits0–6 = minutes (1–120) | `01` = on, 1 min |
| 21 | Polling rate | `02`=4000, `04`=2000, `08`=1000, `80`=1000 power-saving, `40`=125 office | `02` |
| 22 | Flags | `0x01` Slamclick filter, `0x20` multiclick filter unlocked ("I understand…" checkbox), `0x40` Force max sensor fps. The "Motion Jitter Filter" checkbox is never read or written by the tool | `61` |
| 23 | ? (written in sensor section) | | `00` |
| 24 | LED on lift-off (1 = LED stays on; "Disable LED on Lift-Off" writes 0). Glass mode forces 1 | | `01` |
| 25 | LOD | normal: 0…10 = 0.7…1.7 mm; glass mode: 1 = 1.0 mm, 2 = 2.0 mm | `06` = 1.3 mm |
| 26 | Angle snapping | bool | `00` |
| 27 | Ripple control | bool | `00` |
| 28 | Motion sync | bool | `00` |
| 29 | Active CPI slot | 0–3 | `00` |
| 30 | Number of CPI levels | 1–4 | `01` |
| 31–50 | ? 4 × 5 bytes, look like RGB + flag + index (LED tab, probably unused on this model) | | |
| 51–70 | CPI 1–4, 5 bytes each: `split (X≠Y), X u16 LE, Y u16 LE`; 10–30000, rounded to the nearest 10 (≤10000) / 50 (slider 1…1400) | | 1600/800/1600/3200 |
| 71–126 | 8 buttons × 7 bytes: `type, value, u16, u16, filter` | | |
| 127 | Sensor glass mode | bool | `00` |

Button slot order: Left, Right, Middle, Back, Forward, CPI button, Wheel up, Wheel down.
Mapping types: `00` mouse (value 1/2/4/8/16 = L/R/M/back/forward), `01` wheel (`01` up / `ff` down),
`02` key (value = modifiers 1 Ctrl, 2 Shift, 4 Alt, 8 Win; u16 = HID usage), `09` CPI loop (`f1`),
`0c` fixed CPI (u16 X, u16 Y), `18` shortcut (`96` browser, `94` explorer, first u16 = 1),
`20` media (`cd` play/pause, `b5` next, `b6` prev, `e2` mute, `e9` vol+, `ea` vol−), `ff` disabled.
Left-handed mode = left slot mapped to right click and right slot to left click.
Trailing filter byte: `f0` = SPDT safe, `f1` = SPDT speed (left/right only), otherwise multiclick-filter value (slider 0…25, default 8).

## Write packets

`a1 14 0f 1c`, payload at byte 16:
`R23 R24 R25 R26 R27 R17 R30 R29` followed by `R51…R70` (CPI table) — 28 bytes.

`a1 15 0f 0a`, payload at byte 16:
`R28 R21 R22 R20 R77 R84 R91 R98 R105 R19 R127` (motion sync, polling, flags, power saving,
5 × button filter bytes, deep sleep, glass mode). The header says 10 bytes but 11 are sent; verified working.

`a1 16 0f 1c`, byte 6 = chunk index (1, 2), payload at byte 16: buttons `R71…R98`, then `R99…R126`.
The tool reads status after each chunk.

The tool only sends the sections whose bytes changed.

## Open items

- "Sensor Power Mode" combo (dialog 161, control `0x431`): storage byte not found yet
- Surface calibration button: command not identified
- Pairing commands `70`/`71`/`72` not exercised
- Signal level source; meaning of `0f 01` / `0f 0f`
- Exact payload layout of `0d`/`72`

# Endgame Gear OP1 8k (wired) — HID protocol notes

Source: static analysis of the official `Endgame Gear OP1 8k Configuration Tool V1.12.exe`
(sha256 `128478d3…7069`, from github.com/EndgameGear/OP1-8k release `Firmware_1.24`).
Confirmed on hardware (OP1 8k, firmware 1.24, 2026-12-04): firmware query, config read, the
decoding of every setting in the table below, and the `a0 11` write (a CPI change, then a restore;
both read back byte-identical, with no other byte changed). Factory reset is ◐.

## Transport

| Device | VID:PID | Notes |
|---|---|---|
| OP1 8k (USB cable) | `3367:1964` | ◐ the only PID the tool opens (`hid_open(0x3367, 0x1964)`) |

The report descriptor is byte-identical to the 4k dongle's: feature report `0xA1` (64 bytes) and
feature report `0xA0` (1041 bytes, 65 × 16 bytes plus the report ID).
Status handling is the same as on the OP1w 4k v2: `0x01` = OK, `0x03` = busy (the tool retries
for about 1 s).

## Commands

| Op | Meaning | Wait before read |
|---|---|---|
| `a1 02` | Firmware version: byte 17 minor, byte 18 major (`24 01` = 1.24), bytes 20–23 VID/PID LE | 50 ms |
| `a1 12` | Read config. The tool keeps bytes 16…1039 | 80 ms |
| `a0 11` | Write config (see below), then one `a1` read whose status the tool ignores | 300 ms (+50 ms per retry, 3 attempts) |
| `a1 13` | Factory reset | 1100 ms |

## Config image

Same offsets as the OP1w 4k v2 table above where a setting exists on both.
The tool decodes bytes 16…127 only.

| R | Setting | Encoding |
|---|---|---|
| 16, 23, 24, 29 | not editable | passed through unchanged (29 is probably the active CPI level) |
| 21 | Polling rate | divider of 8000 Hz: `08`=1000, `04`=2000, `02`=4000, `01`=8000 |
| 22 | Flags | `0x01` Slamclick filter, `0x10` Motion Jitter Filter |
| 25 | LOD | `01` = 1 mm, `02` = 2 mm |
| 26 / 27 / 28 | Angle snapping / Ripple control / Motion sync | bool |
| 30 | Number of CPI levels | 1–4 |
| 31–50 | LED settings (`CLedDlg`: logo LED, DPI LED, effect) | not decoded |
| 51–70 | CPI 1–4, 5 bytes each: `split (X≠Y), X u16 LE, Y u16 LE` | 50–26000, rounded to the nearest 50 |
| 71–126 | 8 buttons × 7 bytes: `type, value, u16, u16, filter` | same as the OP1w 4k v2 |
| 127 | Glass mode | bool. The tool hides the checkbox (`ShowWindow(SW_HIDE)` on control `0x407`) and only passes the byte through |

Button slots: Left, Right, Middle, Forward, Back, CPI button (not remappable in the tool),
Wheel up, Wheel down. Forward and back are in the opposite order to the OP1w 4k v2: a mouse with
default mappings holds `00 10` in slot 3 and `00 08` in slot 4. Mapping codes are the same as on the OP1w 4k v2.
Filter byte: `f0` = GX Safe Mode, `f1` = GX Speed Mode (left/right only), otherwise multiclick
filter 0…25 (values ≥ 26 show as the default 8).

## Write packet

`a0 11`, bytes 2–15 zero, bytes 16–127 = config image bytes 16–127, bytes 128–1040 zero.
The tool builds the payload from its decoded settings, so every byte it does not decode is
written as zero.

## UI rules

- Motion sync is not available at 8000 Hz. Switching motion sync on moves 8000 Hz to 4000 Hz.
- While glass mode is on, the polling selection is disabled. The stored polling byte is kept.
- Left-handed mode is on when the right slot holds left click.

## Differences from egctl and UnofficialEGGMouseConfig

Both third-party tools read the button table from byte 77 with the filter byte first. The official
tool uses byte 71 with the filter byte last. They also use `09 00` for CPI loop (official: `09 f1`),
media type `20` for browser/explorer (official: `18`), a split flag in the fixed-CPI value byte
(official: `00`), and "force max fps" at byte 129 (not in the official tool).

# Other models (static analysis only, not tested on hardware)

Each official tool was decompiled with Ghidra and compared with the tool of a verified model.

| Model | Tool | Cable PID | Base | Differences from the base |
|---|---|---|---|---|
| XM2 8k | v1.12 (fw 1.24) | `1966` | OP1 8k | none, only the PID |
| OP1 8k Purple Frost | v1.11 (fw 1.25) | `1976` | OP1 8k | CPI 50–30000; LOD byte `a7` = 0.7 mm, `01` = 1 mm, `02` = 2 mm; byte 22 is only Slamclick (0/1), no Motion Jitter Filter; glass mode shown; motion sync allowed at 8000 Hz; status `04` = busy; reset wait 200 ms |
| OP1 8k v2 | v1.00 (fw 1.04) | `1978` | OP1 8k | write copies bytes 16–130; CPI 10–30000 (nearest 10 / 50); active CPI level at 29 editable; LOD 0.7–1.7 mm and glass-mode LOD as on the OP1w 4k v2 (glass mode does not change byte 24); LED on lift-off at 24; angle tuning at 128; multiclick unlock at 130 (whole byte); motion sync allowed at 8000 Hz |
| XM2 8k v2 | v1.01 (fw 1.04) | `1980` | OP1 8k v2 | none in the decoded bytes (decoded separately, same result) |
| OP1w 4k | v1.04 (fw 1.10) | `1972` | OP1w 4k v2 | polling 1000/2000/4000 only; CPI 50–26000 (nearest 50); LOD 1/2 mm; no glass mode, angle tuning, force max fps or multiclick unlock; Motion Jitter Filter at byte 22 bit `10`; sensor section byte 5 always `00`; performance section 10 bytes (no glass mode byte); battery percent only; read wait 400 ms (dongle) / 110 ms (cable) |
| XM2w 4k | v1.04 (fw 1.10) | `1968` | OP1w 4k | none, only the PID |
| XM2w 4k v2 | v1.01 (fw 1.03) | `1982` | OP1w 4k v2 | battery percent only; read wait 400 ms (dongle) / 110 ms (cable). The tool code is built on the OP1w 4k tool, but the bytes are the OP1w 4k v2 bytes |

Rules that every tool applies on write, and eggconfig too:

- Bytes 17–20 are written as zero by the whole-image tools (OP1 8k, Purple Frost, OP1 8k v2, XM2 8k, XM2 8k v2): their encoders never set them.
- Byte 22 is rebuilt from the checkboxes, so unknown bits become zero: mask `11` (OP1 8k, OP1 8k v2, OP1w 4k and their XM2 twins), `61` (OP1w 4k v2, XM2w 4k v2), `01` (Purple Frost).
- On the cable, the wireless 4k tools show 1000 Hz and write `08` on apply. eggconfig keeps the stored polling byte and only refuses a change to another rate on the cable.

All 4k models share the dongle PID `1970`. The tools identify the mouse behind the dongle with
`a1 0e`: the PID at report bytes 18–19 must be the cable PID of the model. eggconfig does the same.
