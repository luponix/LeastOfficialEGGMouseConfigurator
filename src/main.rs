mod action;
mod battery;
mod battery_log;
mod config;
mod hidraw;
mod model;
mod models;
mod mouse;
mod protocol;
mod tui;

use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Parser, Subcommand};

use config::{ClickFilter, Config, Cpi};
use model::{Link, Timer, Toggle};
use mouse::Mouse;

/// Unofficial configuration tool for Endgame Gear mice on Linux (OP1, OP1w, XM2 and XM2w 4k/8k).
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Model to use when several are connected, e.g. op1w-4k-v2 or op1-8k (see README).
    #[arg(long, global = true)]
    mouse: Option<String>,
    /// Append battery readings to ~/.local/state/eggconfig/battery.csv.
    #[arg(long, global = true)]
    battery_log: bool,
    /// Without a command the interactive terminal UI starts.
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Interactive terminal UI.
    Tui,
    /// Show connection, firmware and battery.
    Info,
    /// Show all settings.
    Show,
    /// Change settings; everything given is written in one go.
    Set(SetArgs),
    /// Save the raw config to a file.
    Backup { file: PathBuf },
    /// Write a config saved with `backup` back to the mouse.
    Restore {
        file: PathBuf,
        /// Do not ask before writing to a firmware version this tool was not tested with.
        #[arg(long)]
        yes: bool,
    },
    /// Restore factory settings.
    Reset {
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Args)]
struct SetArgs {
    /// Polling rate as shown by `show`, e.g. 1000, 4000, 8000, 1000-power-saving or 125-office.
    #[arg(long)]
    polling: Option<String>,
    /// CPI for a level, e.g. `1=800` or `2=1600x800` (X x Y). Repeatable.
    #[arg(long, value_parser = parse_cpi)]
    cpi: Vec<(usize, Cpi)>,
    /// Number of enabled CPI levels.
    #[arg(long)]
    cpi_levels: Option<u8>,
    /// Active CPI level, from 1.
    #[arg(long)]
    active_cpi: Option<u8>,
    /// Lift-off distance in mm, e.g. 1.0.
    #[arg(long)]
    lod: Option<String>,
    #[arg(long, value_parser = parse_switch)]
    glass_mode: Option<bool>,
    #[arg(long, value_parser = parse_switch)]
    angle_snapping: Option<bool>,
    #[arg(long, value_parser = parse_switch)]
    ripple_control: Option<bool>,
    /// Sensor angle tuning, -127..127.
    #[arg(long, allow_hyphen_values = true)]
    angle_tuning: Option<i8>,
    /// Keep the sensor LED on during lift-off.
    #[arg(long, value_parser = parse_switch)]
    liftoff_led: Option<bool>,
    #[arg(long, value_parser = parse_switch)]
    motion_sync: Option<bool>,
    #[arg(long, value_parser = parse_switch)]
    force_max_fps: Option<bool>,
    #[arg(long, value_parser = parse_switch)]
    slamclick: Option<bool>,
    #[arg(long, value_parser = parse_switch)]
    motion_jitter_filter: Option<bool>,
    /// The official tool's "I understand that the Multiclick Filter is not a traditional debounce" checkbox.
    #[arg(long, value_parser = parse_switch)]
    multiclick_unlock: Option<bool>,
    /// Minutes until power saving (1-120) or `off`.
    #[arg(long, value_parser = parse_timer)]
    power_saving: Option<TimerSetting>,
    /// Minutes until deep sleep (1-120) or `off`.
    #[arg(long, value_parser = parse_timer)]
    deep_sleep: Option<TimerSetting>,
    /// Remap a button, e.g. `back=key:ctrl+c`, `forward=cpi:1600`, `middle=cpi-loop`. Repeatable.
    #[arg(long, value_parser = parse_assignment)]
    button: Vec<(String, String)>,
    /// Click filter: `BUTTON=0-25`, `left=spdt-safe` or `right=spdt-speed`. Repeatable.
    #[arg(long, value_parser = parse_assignment)]
    filter: Vec<(String, String)>,
    /// Show what would change without writing.
    #[arg(long)]
    dry_run: bool,
    /// Do not ask before writing to a firmware version this tool was not tested with.
    #[arg(long)]
    yes: bool,
}

fn main() -> Result<()> {
    // Exit quietly when stdout is a closed pipe (`eggconfig show | head`) instead of panicking.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    let cli = Cli::parse();
    let key = cli.mouse.as_deref();
    let Some(command) = cli.command else {
        return tui::run(key, cli.battery_log);
    };
    match command {
        Command::Tui => tui::run(key, cli.battery_log),
        Command::Info => info(key, cli.battery_log),
        Command::Show => {
            print!("{}", Mouse::open(key)?.read_config()?);
            Ok(())
        }
        Command::Set(args) => set(key, args),
        Command::Backup { file } => {
            let config = Mouse::open(key)?.read_config()?;
            fs::write(&file, config.to_backup()).with_context(|| format!("writing {}", file.display()))?;
            println!("saved config to {}", file.display());
            Ok(())
        }
        Command::Restore { file, yes } => {
            let bytes = fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
            let backup = Config::from_backup(bytes)?;
            let mouse = Mouse::open(key.or(Some(backup.model().key)))?;
            let current = mouse.read_config()?;
            apply(&mouse, &current, &backup, yes)
        }
        Command::Reset { yes } => {
            let mouse = Mouse::open(key)?;
            check_firmware(&mouse, yes)?;
            if !yes && !confirm(&format!("Restore factory settings of the {}?", mouse.model.name))? {
                bail!("aborted");
            }
            mouse.factory_reset()?;
            println!("factory settings restored");
            Ok(())
        }
    }
}

fn info(key: Option<&str>, log_battery: bool) -> Result<()> {
    let mouse = Mouse::open(key)?;
    let link = match mouse.link {
        Link::Dongle => "wireless (dongle)",
        Link::Wired => "USB cable",
    };
    println!("Mouse:             {}", mouse.model.name);
    println!("Connection:        {link} via {}", mouse.node());
    if let Some(fw) = mouse.usb_firmware() {
        let what = if mouse.link == Link::Dongle { "Dongle firmware:" } else { "USB firmware:" };
        println!("{what:<19}{fw}");
    }
    let firmware = mouse.firmware()?;
    let tested = if firmware.is_tested(mouse.model) { "" } else { ", not tested with eggconfig" };
    match firmware.product_id {
        Some(pid) => println!("Mouse firmware:    {} (PID {pid:04x}{tested})", firmware.version),
        None if tested.is_empty() => println!("Mouse firmware:    {}", firmware.version),
        None => println!("Mouse firmware:    {} (not tested with eggconfig)", firmware.version),
    }
    let Some(battery) = mouse.battery()? else { return Ok(()) };
    let query = mouse.model.protocol.battery.as_ref().unwrap();
    match (battery.millivolts, battery.estimated_percent(mouse.link, query)) {
        (Some(mv), Some(estimate)) => {
            println!("Battery:           {}% ({mv} mV, estimated {estimate}% from voltage)", battery.percent)
        }
        (Some(mv), None) => println!("Battery:           {}% ({mv} mV)", battery.percent),
        (None, _) => println!("Battery:           {}%", battery.percent),
    }
    if log_battery && let Err(e) = battery_log::append(&battery, mouse.link) {
        eprintln!("warning: could not log battery reading: {e:#}");
    }
    Ok(())
}

fn set(key: Option<&str>, args: SetArgs) -> Result<()> {
    let mouse = Mouse::open(key)?;
    let current = mouse.read_config()?;
    let mut new = current.clone();

    // Glass mode changes which LOD values are valid, so it goes first.
    if let Some(on) = args.glass_mode {
        new.set_glass_mode(on)?;
    }
    if let Some(lod) = &args.lod {
        new.set_lod_mm(lod)?;
    }
    if let Some(rate) = &args.polling {
        new.set_polling_rate(rate)?;
    }
    for (level, cpi) in args.cpi {
        new.set_cpi(level, cpi)?;
    }
    if let Some(count) = args.cpi_levels {
        new.set_cpi_count(count)?;
    }
    if let Some(level) = args.active_cpi {
        ensure!(level >= 1, "CPI levels are numbered from 1");
        new.set_active_cpi(level - 1)?;
    }
    if let Some(value) = args.angle_tuning {
        new.set_angle_tuning(value)?;
    }
    let toggles = [
        (Toggle::AngleSnapping, args.angle_snapping),
        (Toggle::RippleControl, args.ripple_control),
        (Toggle::LiftoffLed, args.liftoff_led),
        (Toggle::MotionSync, args.motion_sync),
        (Toggle::ForceMaxFps, args.force_max_fps),
        (Toggle::Slamclick, args.slamclick),
        (Toggle::MotionJitterFilter, args.motion_jitter_filter),
        (Toggle::MulticlickUnlocked, args.multiclick_unlock),
    ];
    for (toggle, value) in toggles {
        if let Some(on) = value {
            new.set_toggle(toggle, on)?;
        }
    }
    if let Some(TimerSetting(minutes)) = args.power_saving {
        new.set_timer(Timer::PowerSaving, minutes)?;
    }
    if let Some(TimerSetting(minutes)) = args.deep_sleep {
        new.set_timer(Timer::DeepSleep, minutes)?;
    }
    for (button, action) in &args.button {
        let slot = new.slot_index(button)?;
        let action = new.parse_action(action)?;
        new.set_action(slot, action);
    }
    for (button, filter) in &args.filter {
        let slot = new.slot_index(button)?;
        new.set_click_filter(slot, ClickFilter::parse(filter)?)?;
    }

    mouse.check(&current, &new)?;
    if args.dry_run {
        print_changes(&current, &new);
        return Ok(());
    }
    apply(&mouse, &current, &new, args.yes)
}

fn apply(mouse: &Mouse, current: &Config, new: &Config, yes: bool) -> Result<()> {
    if !print_changes(current, new) {
        return Ok(());
    }
    check_firmware(mouse, yes)?;
    let (parts, _) = mouse.write_and_verify(current, new)?;
    println!("written and verified ({})", parts.join(", "));
    Ok(())
}

/// Returns whether anything changed.
fn print_changes(current: &Config, new: &Config) -> bool {
    let before = current.to_string();
    let after = new.to_string();
    let changes: Vec<_> = before.lines().zip(after.lines()).filter(|(b, a)| b != a).collect();
    if changes.is_empty() {
        println!("nothing to change");
        return false;
    }
    for (b, a) in changes {
        println!("{}  ->  {}", b.trim(), a.trim());
    }
    true
}

/// Asks before writing to a firmware version the model's layout was not verified with.
fn check_firmware(mouse: &Mouse, yes: bool) -> Result<()> {
    let firmware = mouse.firmware()?;
    if firmware.is_tested(mouse.model) {
        return Ok(());
    }
    if mouse.model.tested_firmware.is_empty() {
        eprintln!(
            "warning: eggconfig was not tested on a real {} yet. Its layout comes from the official tool.\n\
             Make a backup first (eggconfig backup FILE). `eggconfig reset` restores factory settings.",
            mouse.model.name
        );
    } else {
        eprintln!(
            "warning: eggconfig was tested with {} firmware {}, but this mouse has firmware {}.\n\
             The settings layout may differ. Make a backup first (eggconfig backup FILE).",
            mouse.model.name,
            mouse.model.tested_firmware.join(", "),
            firmware.version
        );
    }
    if !yes && !confirm("Write anyway?")? {
        bail!("aborted");
    }
    Ok(())
}

fn confirm(question: &str) -> Result<bool> {
    print!("{question} [y/N] ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().eq_ignore_ascii_case("y"))
}

fn parse_switch(s: &str) -> Result<bool> {
    match s {
        "on" | "true" | "1" => Ok(true),
        "off" | "false" | "0" => Ok(false),
        _ => bail!("expected on or off"),
    }
}

/// Minutes of inactivity, `None` = off.
#[derive(Clone)]
struct TimerSetting(Option<u8>);

fn parse_timer(s: &str) -> Result<TimerSetting> {
    if s == "off" {
        return Ok(TimerSetting(None));
    }
    let minutes: u8 = s.parse().context("expected minutes (1-120) or off")?;
    ensure!((1..=120).contains(&minutes), "minutes must be 1-120");
    Ok(TimerSetting(Some(minutes)))
}

fn parse_cpi(s: &str) -> Result<(usize, Cpi)> {
    let (level, value) = s.split_once('=').context("expected LEVEL=CPI, e.g. 1=800 or 2=1600x800")?;
    let level: usize = level.parse().context("invalid CPI level")?;
    ensure!(level >= 1, "CPI levels are numbered from 1");
    let (x, y) = value.split_once('x').unwrap_or((value, value));
    Ok((level - 1, Cpi { x: x.parse().context("invalid CPI")?, y: y.parse().context("invalid CPI")? }))
}

/// `BUTTON=VALUE`; both halves are checked against the connected model later.
fn parse_assignment(s: &str) -> Result<(String, String)> {
    let (button, value) = s.split_once('=').context("expected BUTTON=VALUE, e.g. back=key:ctrl+c or middle=8")?;
    Ok((button.to_string(), value.to_string()))
}
