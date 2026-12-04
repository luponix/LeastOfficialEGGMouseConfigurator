# LeastOfficialEGGMouseConfigurator

`eggconfig` allows configuring Endgame Gear mice on Linux, from a terminal UI or the command line.

Implemented with the help of LLM tooling. I only own the OP1 8k and OP1w 4k v2, so please regard the others as experimental.

For the worst case, you can back up the current mouse config and restore it, or reset/set it using Endgame Gear's official tools. If you find issues or inaccuracies, please share them either [here](https://github.com/luponix/LeastOfficialEGGMouseConfigurator/issues) or @luponix on Discord.

## Supported mice

| Model | `--mouse` | Connection | Official tool | Tested on hardware |
|---|---|---|---|---|
| OP1 8k | `op1-8k` | cable | v1.12, firmware 1.24 | yes |
| OP1 8k Purple Frost | `op1-8k-purple-frost` | cable | v1.11, firmware 1.25 | no |
| OP1 8k v2 | `op1-8k-v2` | cable | v1.00, firmware 1.04 | no |
| OP1w 4k | `op1w-4k` | dongle, cable | v1.04, firmware 1.10 | no |
| OP1w 4k v2 | `op1w-4k-v2` | dongle, cable | v1.00, firmware 1.03 | yes |
| XM2 8k | `xm2-8k` | cable | v1.12, firmware 1.24 | no |
| XM2 8k v2 | `xm2-8k-v2` | cable | v1.01, firmware 1.04 | no |
| XM2w 4k | `xm2w-4k` | dongle, cable | v1.04, firmware 1.10 | no |
| XM2w 4k v2 | `xm2w-4k-v2` | dongle, cable | v1.01, firmware 1.03 | no |

For an untested mouse or firmware version, the tool asks before every write.

## Install

Download a package from the [Releases](https://github.com/luponix/LeastOfficialEGGMouseConfigurator/releases) page:

- Debian, Ubuntu: `sudo apt install ./eggconfig_*.deb`
- Fedora, openSUSE: `sudo dnf install ./eggconfig-*.rpm`
- Other distributions: extract the `.tar.gz`, then:

  ```sh
  sudo install -m755 eggconfig /usr/local/bin/
  sudo install -m644 70-eggconfig.rules /etc/udev/rules.d/
  sudo udevadm control --reload && sudo udevadm trigger
  ```

The udev rule gives your user access to the mouse without root. Reconnect the mouse after you install it.

From source (Rust 1.88 or newer):

```sh
cargo install --path .
sudo install -m644 70-eggconfig.rules /etc/udev/rules.d/
```

## Commands

| Command | Action |
|---|---|
| `eggconfig` or `eggconfig tui` | terminal UI |
| `eggconfig info` | connection, firmware, battery |
| `eggconfig show` | all settings, and the values the mouse accepts |
| `eggconfig set <options>` | change settings (see below) |
| `eggconfig backup <file>` | save the config to a file |
| `eggconfig restore <file> [--yes]` | write a backup back to the mouse |
| `eggconfig reset [--yes]` | factory settings |

Global options:

| Option | Action |
|---|---|
| `--mouse <model>` | select the mouse when more than one is connected |
| `--battery-log` | append battery readings to `~/.local/state/eggconfig/battery.csv` |

Make a backup before you change settings for the first time.

## Terminal UI

| Key | Action |
|---|---|
| `↑` `↓` | select a setting |
| `←` `→` | change the value |
| `Enter` | toggle, or edit text (CPI `1600x800`, action `key:ctrl+c`) |
| `Tab`, `1`–`9` | switch page |
| `a` | apply changes, then read back and compare |
| `u` | discard changes |
| `r` | read again from the mouse |
| `m` | switch to the next connected mouse |
| `q` | quit |

Mouse: click tabs, rows and values. Right-click a value to step back.

## Settings

`eggconfig set` writes all given options in one go, then reads the config back and compares it. An option that the mouse does not have gives an error, and nothing is written.

| Option | Values | Example |
|---|---|---|
| `--polling` | a rate from the table below | `--polling 4000` |
| `--cpi` | `<level>=<cpi>` or `<level>=<x>x<y>`, repeatable | `--cpi 1=800 --cpi 2=1600x800` |
| `--cpi-levels` | number of enabled levels, 1–4 | `--cpi-levels 2` |
| `--active-cpi` | active level, 1–4 | `--active-cpi 1` |
| `--lod` | lift-off distance in mm | `--lod 1.0` |
| `--glass-mode` | `on`, `off` | |
| `--angle-snapping` | `on`, `off` | |
| `--ripple-control` | `on`, `off` | |
| `--angle-tuning` | −127 to 127 | `--angle-tuning -8` |
| `--liftoff-led` | `on`, `off` (on = LED stays on during lift-off) | |
| `--motion-sync` | `on`, `off` | |
| `--force-max-fps` | `on`, `off` | |
| `--slamclick` | `on`, `off` | |
| `--motion-jitter-filter` | `on`, `off` | |
| `--multiclick-unlock` | `on`, `off` (the "I understand…" checkbox of the official tool) | |
| `--power-saving` | minutes 1–120, or `off` | `--power-saving 5` |
| `--deep-sleep` | minutes 1–120, or `off` | `--deep-sleep off` |
| `--button` | `<button>=<action>`, repeatable | `--button back=key:ctrl+c` |
| `--filter` | `<button>=<0–25>`, `spdt-safe`, `spdt-speed` (left/right only), repeatable | `--filter left=spdt-safe` |
| `--dry-run` | show the changes, write nothing | |
| `--yes` | do not ask before writing to an untested mouse or firmware | |

`on`/`off` also accept `true`/`false` and `1`/`0`.

### Settings per mouse

| | OP1w/XM2w 4k v2 | OP1w/XM2w 4k | OP1/XM2 8k | OP1 8k Purple Frost | OP1/XM2 8k v2 |
|---|---|---|---|---|---|
| Polling (Hz) | 125-office, 1000-power-saving, 1000, 2000, 4000 | 1000, 2000, 4000 | 1000, 2000, 4000, 8000 | 1000, 2000, 4000, 8000 | 1000, 2000, 4000, 8000 |
| CPI | 10–30000, step 10 (step 50 above 10000) | 50–26000, step 50 | 50–26000, step 50 | 50–30000, step 50 | 10–30000, step 10 (step 50 above 10000) |
| Active CPI level | ✓ | | | | ✓ |
| LOD (mm) | 0.7–1.7, glass mode: 1.0, 2.0 | 1.0, 2.0 | 1.0, 2.0 | 0.7, 1.0, 2.0 | 0.7–1.7, glass mode: 1.0, 2.0 |
| Glass mode | ✓ | | | ✓ | ✓ |
| Angle snapping, ripple control, motion sync, Slamclick | ✓ | ✓ | ✓ | ✓ | ✓ |
| Angle tuning | ✓ | | | | ✓ |
| LED on lift-off | ✓ | ✓ | | | ✓ |
| Force max fps | ✓ | | | | |
| Motion jitter filter | | ✓ | ✓ | | ✓ |
| Multiclick unlock | ✓ | | | | ✓ |
| Power saving, deep sleep | ✓ | ✓ | | | |

Rules:

- OP1 8k, XM2 8k: no motion sync at 8000 Hz.
- Wireless mice on the cable: polling 1000 Hz only. The rate stored for the dongle stays unchanged.
- CPI values are rounded to the nearest step.

### Buttons

Button names: `left`, `right`, `middle`, `back`, `forward`, `cpi-button`, `wheel-up`, `wheel-down`.

| Action | Meaning |
|---|---|
| `left`, `right`, `middle`, `back`, `forward` | mouse buttons |
| `wheel-up`, `wheel-down` | scroll |
| `cpi-loop` | next CPI level |
| `cpi:<n>`, `cpi:<x>x<y>` | fixed CPI |
| `key:[ctrl+][shift+][alt+][win+]<key>` | keyboard key, for example `key:ctrl+shift+f5` |
| `browser`, `explorer` | open browser, file manager |
| `play-pause`, `next`, `previous`, `mute`, `volume-up`, `volume-down` | media keys |
| `disabled` | no action |

Keys: `a`–`z`, `0`–`9`, `f1`–`f24`, `enter`, `esc`, `backspace`, `tab`, `space`, `minus`, `equal`, `leftbracket`, `rightbracket`, `backslash`, `semicolon`, `apostrophe`, `grave`, `comma`, `period`, `slash`, `capslock`, `printscreen`, `scrolllock`, `pause`, `insert`, `home`, `pageup`, `delete`, `end`, `pagedown`, `up`, `down`, `left`, `right`, or a raw HID usage like `0x68`.

Left-handed mode: `--button left=right --button right=left`.

## Not supported

Pairing, surface calibration, sensor power mode, firmware updates.

## Adding a mouse

Models are compiled into the binary.

Each model is one data file in `src/models/`:

- `interfaces`: USB product IDs, dongle or cable
- `protocol`: commands, wait times, write method
- `layout`: the location of each setting in the config

The known protocol is in [PROTOCOL.md](PROTOCOL.md).

1. Find the product ID with `lsusb` (vendor `3367`).
2. Copy the most similar model file, give it a new `key` (for example `op1-8k-se`), and change the values. A USB capture of the official Windows tool (Wireshark with USBPcap) shows which bytes each setting changes.
3. Add the model to `MODELS` in `src/model.rs` and to `src/models/mod.rs`.
4. Add the product IDs to `70-eggconfig.rules`.
5. Test on the mouse, with the key from step 2:

   ```sh
   eggconfig --mouse <key> backup original.bin
   eggconfig --mouse <key> show                  # compare with the official tool
   eggconfig --mouse <key> set --cpi 1=1000      # any CPI that differs from the current one
   eggconfig --mouse <key> restore original.bin
   ```

6. Save the config without the backup header (`tail -c 1038 original.bin > testdata/<key>.bin`) and run `cargo test`. The tests also check every offset of every model.

A new setting type or write method needs code in `src/model.rs`. In the pull request, name the firmware version you tested with.

## License

MIT, see [LICENSE](LICENSE).
