use std::cell::Cell;
use std::io;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton,
    MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Table, TableState, Tabs};
use ratatui::{DefaultTerminal, Frame};

use crate::battery::Battery;
use crate::battery_log;
use crate::config::{ClickFilter, Config, Cpi};
use crate::model::{Group, Link, Model, Timer, Toggle};
use crate::mouse::{self, Mouse};

/// The firmware reports battery in 5 % steps, so polling more often gains nothing.
const BATTERY_REFRESH: Duration = Duration::from_secs(60);
/// Background reads only happen after this much input silence, so they never stall interaction.
const IDLE_BEFORE_REFRESH: Duration = Duration::from_secs(1);

// Table geometry, shared by rendering and mouse hit-testing.
const HIGHLIGHT_SYMBOL: &str = "▶ ";
const MARK_WIDTH: u16 = 2;
const LABEL_WIDTH: u16 = 28;
const COLUMN_SPACING: u16 = 1;

#[derive(Clone, Copy)]
enum Field {
    Cpi(usize),
    CpiLevels,
    ActiveCpi,
    Lod,
    GlassMode,
    Toggle(Toggle),
    AngleTuning,
    Polling,
    Filter(usize),
    Timer(Timer),
    Action(usize),
}

struct Tab {
    title: &'static str,
    fields: Vec<Field>,
}

/// Pages like the official tools, holding only what the model has; empty pages are left out.
fn tabs(config: &Config) -> Vec<Tab> {
    let toggles = |group: Group| config.toggles().filter(move |t| t.group() == group).map(Field::Toggle);

    let mut sensor: Vec<Field> = (0..config.cpi_levels()).map(Field::Cpi).collect();
    sensor.push(Field::CpiLevels);
    if config.active_cpi().is_some() {
        sensor.push(Field::ActiveCpi);
    }
    sensor.push(Field::Lod);
    if config.glass_mode().is_some() {
        sensor.push(Field::GlassMode);
    }
    sensor.extend(toggles(Group::Sensor));

    let mut performance = vec![Field::Polling];
    performance.extend(toggles(Group::Performance));
    if config.angle_tuning().is_some() {
        performance.push(Field::AngleTuning);
    }
    let slots = 0..config.slots().len();
    performance.extend(slots.clone().filter(|&i| config.click_filter(i).is_some()).map(Field::Filter));

    let power = config.timers().map(Field::Timer).collect();
    let buttons = slots.map(Field::Action).collect();

    [("Sensor", sensor), ("Performance", performance), ("Power", power), ("Buttons", buttons)]
        .into_iter()
        .filter(|(_, fields)| !fields.is_empty())
        .map(|(title, fields)| Tab { title, fields })
        .collect()
}

impl Field {
    fn label(self, config: &Config) -> String {
        match self {
            Field::Cpi(level) => format!("CPI {}", level + 1),
            Field::CpiLevels => "CPI levels".into(),
            Field::ActiveCpi => "Active CPI level".into(),
            Field::Lod => "Lift-off distance".into(),
            Field::GlassMode => "Glass mode".into(),
            Field::Toggle(toggle) => toggle.label().into(),
            Field::Timer(timer) => timer.label().into(),
            Field::AngleTuning => "Sensor angle tuning".into(),
            Field::Polling => "Polling rate".into(),
            Field::Filter(slot) => format!("{} click filter", config.slots()[slot].label),
            Field::Action(slot) => config.slots()[slot].label.into(),
        }
    }

    fn value(self, config: &Config) -> String {
        let on = |b: Option<bool>| if b == Some(true) { "on" } else { "off" }.to_string();
        match self {
            Field::Cpi(level) => {
                let cpi = config.cpi(level);
                let value = if cpi.x == cpi.y { cpi.x.to_string() } else { format!("{} × {}", cpi.x, cpi.y) };
                if level < config.cpi_count() as usize { value } else { format!("{value} (unused)") }
            }
            Field::CpiLevels => config.cpi_count().to_string(),
            Field::ActiveCpi => config.active_cpi().map_or(String::new(), |a| (a + 1).to_string()),
            Field::Lod => config.lod_mm(),
            Field::GlassMode => on(config.glass_mode()),
            Field::Toggle(toggle) => on(config.toggle(toggle)),
            Field::AngleTuning => config.angle_tuning().map_or(String::new(), |a| a.to_string()),
            Field::Polling => config.polling_rate().unwrap_or("unknown").into(),
            Field::Filter(slot) => config.click_filter(slot).map_or(String::new(), |f| f.to_string()),
            Field::Timer(timer) => config.timer(timer).map_or("off".into(), |m| format!("after {m} min")),
            Field::Action(slot) => config.action(slot).to_string(),
        }
    }

    fn hint(self, config: &Config) -> String {
        match self {
            Field::Cpi(_) => "←/→ ±50 (±100 above 10000) · Enter: type a value, e.g. 800 or 1600x800".into(),
            Field::AngleTuning => "←/→ ±1 · Enter: type a value (-127..127)".into(),
            Field::Timer(..) => "←/→ ±1 minute, below 1 = off · Enter: type minutes or off".into(),
            Field::Action(_) => "←/→ cycle presets · Enter: type an action, e.g. key:ctrl+c or cpi:1600".into(),
            Field::Filter(slot) if ClickFilter::choices(config.slots()[slot].filter)[0] == ClickFilter::SpdtSafe => {
                "←/→ SPDT safe, SPDT speed, multiclick 0-25".into()
            }
            Field::Filter(_) => "←/→ multiclick filter 0-25".into(),
            Field::Lod => {
                let options: Vec<_> = config.lod_options().iter().map(|o| o.1).collect();
                format!("←/→ cycle: {} mm", options.join(", "))
            }
            _ => "←/→ or Enter to change".into(),
        }
    }

    /// Initial text for free-form editing, if the field supports it.
    fn input_text(self, config: &Config) -> Option<String> {
        match self {
            Field::Cpi(level) => {
                let cpi = config.cpi(level);
                Some(if cpi.x == cpi.y { cpi.x.to_string() } else { format!("{}x{}", cpi.x, cpi.y) })
            }
            Field::AngleTuning => config.angle_tuning().map(|a| a.to_string()),
            Field::Timer(timer) => Some(config.timer(timer).map_or("off".into(), |m| m.to_string())),
            Field::Action(slot) => Some(config.action(slot).to_string()),
            _ => None,
        }
    }

    fn set_text(self, config: &mut Config, text: &str) -> Result<()> {
        let text = text.trim();
        match self {
            Field::Cpi(level) => {
                let (x, y) = text.split_once('x').unwrap_or((text, text));
                config.set_cpi(level, Cpi { x: x.trim().parse()?, y: y.trim().parse()? })
            }
            Field::AngleTuning => config.set_angle_tuning(text.parse()?),
            Field::Timer(timer) => {
                let minutes = if text == "off" { None } else { Some(text.parse()?) };
                config.set_timer(timer, minutes)
            }
            Field::Action(slot) => {
                let action = config.parse_action(text)?;
                config.set_action(slot, action);
                Ok(())
            }
            _ => bail!("not editable"),
        }
    }

    fn adjust(self, config: &mut Config, delta: i32) -> Result<()> {
        match self {
            Field::Cpi(level) => {
                let cpi = config.cpi(level);
                let layout = &config.model().layout.cpi;
                let step = |v: u16| {
                    let step = layout.step_at(v).max(50) as i32;
                    (v as i32 + delta * step).clamp(layout.min as i32, layout.max as i32) as u16
                };
                config.set_cpi(level, Cpi { x: step(cpi.x), y: step(cpi.y) })
            }
            Field::CpiLevels => {
                let count = (config.cpi_count() as i32 + delta).clamp(1, config.cpi_levels() as i32);
                config.set_cpi_count(count as u8)
            }
            Field::ActiveCpi => {
                let count = config.cpi_count() as i32;
                let active = config.active_cpi().unwrap_or(0) as i32;
                config.set_active_cpi((active + delta).rem_euclid(count) as u8)
            }
            Field::Lod => {
                let options = config.lod_options();
                let current = config.lod_mm();
                let index = options.iter().position(|o| current.starts_with(o.1)).unwrap_or(0);
                config.set_lod_mm(options[cycle(index, delta, options.len())].1)
            }
            Field::GlassMode => config.set_glass_mode(config.glass_mode() != Some(true)),
            Field::Toggle(toggle) => config.set_toggle(toggle, config.toggle(toggle) != Some(true)),
            Field::AngleTuning => {
                let angle = config.angle_tuning().unwrap_or(0) as i32;
                config.set_angle_tuning((angle + delta).clamp(-127, 127) as i8)
            }
            Field::Polling => {
                let keys: Vec<_> = config.polling_keys().collect();
                let index = config.polling_key().and_then(|k| keys.iter().position(|r| *r == k)).unwrap_or(0);
                config.set_polling_rate(keys[cycle(index, delta, keys.len())])
            }
            Field::Filter(slot) => {
                let choices = ClickFilter::choices(config.slots()[slot].filter);
                let current = config.click_filter(slot);
                let index = choices.iter().position(|c| Some(*c) == current).unwrap_or(0);
                let index = (index as i32 + delta).clamp(0, choices.len() as i32 - 1) as usize;
                config.set_click_filter(slot, choices[index])
            }
            Field::Timer(timer) => {
                let minutes = match config.timer(timer) {
                    None if delta > 0 => Some(config.stored_timer_minutes(timer)),
                    None => None,
                    Some(m) if m as i32 + delta < 1 => None,
                    Some(m) => Some((m as i32 + delta).min(120) as u8),
                };
                config.set_timer(timer, minutes)
            }
            Field::Action(slot) => {
                let presets = config.action_presets();
                let current = config.action(slot);
                let index = match presets.iter().position(|a| *a == current) {
                    Some(i) => cycle(i, delta, presets.len()),
                    None => 0,
                };
                config.set_action(slot, presets[index]);
                Ok(())
            }
        }
    }

    fn is_toggle(self) -> bool {
        matches!(self, Field::GlassMode | Field::Toggle(..))
    }
}

fn cycle(index: usize, delta: i32, len: usize) -> usize {
    (index as i32 + delta).rem_euclid(len as i32) as usize
}

/// Text entry prefilled with the current value; the first typed character replaces it.
struct Input {
    text: String,
    pristine: bool,
}

enum StatusKind {
    Info,
    Success,
    Error,
}

struct Device {
    link: Link,
    usb_firmware: Option<String>,
    mouse_firmware: Option<String>,
    /// False also when the version could not be read.
    firmware_tested: bool,
    battery: Option<Battery>,
    battery_read_at: Instant,
    /// Set while neither the dongle nor the cable is present; cleared when one comes back.
    disconnected: bool,
}

struct App {
    mouse: Mouse,
    device: Device,
    saved: Config,
    edited: Config,
    tabs: Vec<Tab>,
    tab: usize,
    rows: Vec<usize>,
    input: Option<Input>,
    status: (StatusKind, String),
    /// Supported mice that are connected now, refreshed while idle.
    connected: Vec<&'static Model>,
    confirm_quit: bool,
    confirm_switch: bool,
    confirm_untested_apply: bool,
    log_battery: bool,
    quit: bool,
    /// Where the last frame put the tab bar and the field table, for mouse hit-testing.
    tabs_area: Cell<Rect>,
    body_area: Cell<Rect>,
    /// First visible row per tab, kept between frames so the table doesn't jump.
    scroll_offsets: Vec<Cell<usize>>,
}

/// Turns terminal mouse reporting on for the lifetime of the value.
struct MouseCapture;

impl MouseCapture {
    fn enable() -> Result<Self> {
        execute!(io::stdout(), EnableMouseCapture)?;
        Ok(Self)
    }
}

impl Drop for MouseCapture {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableMouseCapture);
    }
}

/// Work that blocks on the mouse; the UI shows a message first.
enum Request {
    Apply,
    Reload,
    SwitchMouse,
}

/// Opens the mouse of `mouse_key`, or else the first connected one; `m` switches between them.
pub fn run(mouse_key: Option<&str>, log_battery: bool) -> Result<()> {
    let connected = mouse::connected_models()?;
    let key = match (mouse_key, connected.first()) {
        (Some(key), _) => Some(key),
        (None, Some(first)) => Some(first.key),
        (None, None) => None,
    };
    let mouse = Mouse::open(key)?;
    let saved = mouse.read_config()?;
    let mut app = App {
        device: read_device(&mouse, log_battery),
        mouse,
        edited: saved.clone(),
        saved,
        tabs: Vec::new(),
        tab: 0,
        rows: Vec::new(),
        input: None,
        status: (StatusKind::Info, "Settings loaded from the mouse".into()),
        connected,
        confirm_quit: false,
        confirm_switch: false,
        confirm_untested_apply: false,
        log_battery,
        quit: false,
        tabs_area: Cell::default(),
        body_area: Cell::default(),
        scroll_offsets: Vec::new(),
    };
    app.rebuild_tabs();
    ratatui::run(|terminal| {
        let _mouse = MouseCapture::enable()?;
        app.main_loop(terminal)
    })
}

fn link_name(link: Link) -> &'static str {
    match link {
        Link::Dongle => "Wireless (dongle)",
        Link::Wired => "USB cable",
    }
}

/// With `log`, every reading also goes to the battery log; a failing log must not break the UI.
fn read_battery(mouse: &Mouse, log: bool) -> Option<Battery> {
    let battery = mouse.battery().ok()??;
    if log {
        let _ = battery_log::append(&battery, mouse.link);
    }
    Some(battery)
}

fn read_device(mouse: &Mouse, log_battery: bool) -> Device {
    let firmware = mouse.firmware().ok();
    Device {
        link: mouse.link,
        usb_firmware: mouse.usb_firmware(),
        firmware_tested: firmware.as_ref().is_some_and(|f| f.is_tested(mouse.model)),
        mouse_firmware: firmware.map(|f| f.version),
        battery: read_battery(mouse, log_battery),
        battery_read_at: Instant::now(),
        disconnected: false,
    }
}

impl App {
    /// Pages depend on the model, so they are rebuilt when the mouse changes.
    fn rebuild_tabs(&mut self) {
        self.tabs = tabs(&self.saved);
        self.tab = 0;
        self.rows = vec![0; self.tabs.len()];
        self.scroll_offsets = self.tabs.iter().map(|_| Cell::default()).collect();
    }

    /// The connected mouse after the current one, if there is another.
    fn next_model(&self) -> Option<&'static Model> {
        let current = self.connected.iter().position(|m| std::ptr::eq(*m, self.mouse.model))?;
        let next = self.connected[(current + 1) % self.connected.len()];
        (!std::ptr::eq(next, self.mouse.model)).then_some(next)
    }

    fn switch_mouse(&mut self) -> Result<String> {
        let model = self.next_model().context("no other mouse connected")?;
        let mouse = Mouse::open(Some(model.key))?;
        let saved = mouse.read_config()?;
        self.device = read_device(&mouse, self.log_battery);
        self.mouse = mouse;
        self.edited = saved.clone();
        self.saved = saved;
        self.rebuild_tabs();
        Ok(format!("Switched to the {}", model.name))
    }

    fn main_loop(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        while !self.quit {
            terminal.draw(|frame| self.render(frame))?;
            if !event::poll(IDLE_BEFORE_REFRESH)? {
                self.follow_link_change();
                self.refresh_battery_if_due();
                continue;
            }
            let request = match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => self.on_key(key),
                Event::Mouse(mouse) => {
                    self.on_mouse(mouse)?;
                    None
                }
                _ => None,
            };
            if let Some(request) = request {
                let message = match request {
                    Request::Apply => "Writing to the mouse…",
                    Request::Reload | Request::SwitchMouse => "Reading from the mouse…",
                };
                self.status = (StatusKind::Info, message.into());
                terminal.draw(|frame| self.render(frame))?;
                self.run_request(request);
            }
        }
        Ok(())
    }

    /// Reopens the mouse when the user swaps between dongle and cable. Unsaved edits are kept:
    /// it is the same mouse with the same config, only reached another way.
    fn follow_link_change(&mut self) {
        if let Ok(connected) = mouse::connected_models() {
            self.connected = connected;
        }
        if self.mouse.is_preferred() {
            return;
        }
        match Mouse::open(Some(self.mouse.model.key)) {
            Ok(mouse) => {
                self.mouse = mouse;
                self.device = read_device(&self.mouse, self.log_battery);
                self.status = (StatusKind::Info, format!("Switched to {}", link_name(self.device.link)));
            }
            Err(_) if !self.device.disconnected => {
                self.device.disconnected = true;
                self.status = (StatusKind::Error, "Mouse disconnected, waiting for dongle or cable".into());
            }
            Err(_) => {}
        }
    }

    fn refresh_battery_if_due(&mut self) {
        if self.device.disconnected || self.input.is_some() || self.device.battery_read_at.elapsed() < BATTERY_REFRESH {
            return;
        }
        // Keep the last value if the mouse is asleep; it will be retried next interval.
        if let Some(battery) = read_battery(&self.mouse, self.log_battery) {
            self.device.battery = Some(battery);
        }
        self.device.battery_read_at = Instant::now();
    }

    fn fields(&self) -> Vec<Field> {
        self.tabs[self.tab].fields.clone()
    }

    fn selected(&self) -> Field {
        self.fields()[self.rows[self.tab]]
    }

    fn pending_changes(&self) -> usize {
        self.tabs
            .iter()
            .flat_map(|t| &t.fields)
            .filter(|f| f.value(&self.saved) != f.value(&self.edited))
            .count()
    }

    fn on_key(&mut self, key: KeyEvent) -> Option<Request> {
        if self.input.is_some() {
            self.on_input_key(key);
            return None;
        }
        let quit_requested = matches!(key.code, KeyCode::Char('q') | KeyCode::Esc)
            || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL));
        if !quit_requested {
            self.confirm_quit = false;
        }
        if key.code != KeyCode::Char('m') {
            self.confirm_switch = false;
        }
        if key.code != KeyCode::Char('a') {
            self.confirm_untested_apply = false;
        }

        let row_count = self.fields().len();
        match key.code {
            _ if quit_requested => {
                if self.pending_changes() == 0 || self.confirm_quit {
                    self.quit = true;
                } else {
                    self.confirm_quit = true;
                    self.status = (StatusKind::Error, "Unapplied changes. Press q again to quit without applying.".into());
                }
            }
            KeyCode::Tab => self.tab = (self.tab + 1) % self.tabs.len(),
            KeyCode::BackTab => self.tab = (self.tab + self.tabs.len() - 1) % self.tabs.len(),
            KeyCode::Char(c @ '1'..='9') if (c as usize - '1' as usize) < self.tabs.len() => {
                self.tab = c as usize - '1' as usize
            }
            KeyCode::Up | KeyCode::Char('k') => self.rows[self.tab] = (self.rows[self.tab] + row_count - 1) % row_count,
            KeyCode::Down | KeyCode::Char('j') => self.rows[self.tab] = (self.rows[self.tab] + 1) % row_count,
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Char('-') => self.adjust(-1),
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Char('+') => self.adjust(1),
            KeyCode::Enter | KeyCode::Char(' ') => self.activate(),
            KeyCode::Char('a') => {
                if self.pending_changes() == 0 {
                    self.status = (StatusKind::Info, "Nothing to apply".into());
                } else if self.device.firmware_tested || self.confirm_untested_apply {
                    self.confirm_untested_apply = false;
                    return Some(Request::Apply);
                } else {
                    self.confirm_untested_apply = true;
                    let tested = self.mouse.model.tested_firmware.join(", ");
                    let warning = if tested.is_empty() {
                        "eggconfig was not tested on this model yet. Press a again to write anyway.".into()
                    } else {
                        format!("eggconfig was tested with firmware {tested} only. Press a again to write anyway.")
                    };
                    self.status = (StatusKind::Error, warning);
                }
            }
            KeyCode::Char('u') => {
                self.edited = self.saved.clone();
                self.status = (StatusKind::Info, "Changes discarded".into());
            }
            KeyCode::Char('r') => return Some(Request::Reload),
            KeyCode::Char('m') => match self.next_model() {
                None => self.status = (StatusKind::Info, "No other mouse connected".into()),
                Some(_) if self.pending_changes() == 0 || self.confirm_switch => {
                    self.confirm_switch = false;
                    return Some(Request::SwitchMouse);
                }
                Some(model) => {
                    self.confirm_switch = true;
                    self.status = (
                        StatusKind::Error,
                        format!("Unapplied changes. Press m again to switch to the {} without applying.", model.name),
                    );
                }
            },
            _ => {}
        }
        None
    }

    /// Enter on a field: toggle it, or open the text entry if it has one.
    fn activate(&mut self) {
        let field = self.selected();
        match field.input_text(&self.edited) {
            Some(text) if !field.is_toggle() => self.input = Some(Input { text, pristine: true }),
            _ => self.adjust(1),
        }
    }

    fn on_mouse(&mut self, mouse: MouseEvent) -> Result<()> {
        if self.input.is_some() {
            return Ok(());
        }
        let position = Position::new(mouse.column, mouse.row);
        let row_count = self.fields().len();
        match mouse.kind {
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                // One wheel notch can arrive as a burst of events; treat the burst as one step.
                while event::poll(Duration::from_millis(15))? {
                    match event::read()? {
                        Event::Mouse(next) if next.kind == mouse.kind => {}
                        other => {
                            if let Event::Key(key) = other
                                && key.kind == KeyEventKind::Press
                            {
                                self.on_key(key);
                            }
                            break;
                        }
                    }
                }
                let row = &mut self.rows[self.tab];
                *row = match mouse.kind {
                    MouseEventKind::ScrollDown => (*row + 1).min(row_count - 1),
                    _ => row.saturating_sub(1),
                };
            }
            MouseEventKind::Down(button @ (MouseButton::Left | MouseButton::Right)) => {
                if let Some(tab) = self.tab_at(position) {
                    self.tab = tab;
                } else if let Some((row, on_value)) = self.row_at(position) {
                    let was_selected = row == self.rows[self.tab];
                    self.rows[self.tab] = row;
                    self.confirm_quit = false;
                    match button {
                        MouseButton::Right if on_value => self.adjust(-1),
                        MouseButton::Left if on_value || was_selected => self.activate(),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn tab_titles(&self) -> impl Iterator<Item = String> {
        self.tabs.iter().enumerate().map(|(i, t)| format!(" {} {} ", i + 1, t.title))
    }

    fn tab_at(&self, position: Position) -> Option<usize> {
        let area = self.tabs_area.get();
        if !area.contains(position) {
            return None;
        }
        let mut x = area.x;
        for (i, title) in self.tab_titles().enumerate() {
            // Tabs pads every title with one space on each side.
            let width = title.chars().count() as u16 + 2;
            if position.x < x + width {
                return Some(i);
            }
            x += width;
        }
        None
    }

    /// Field row under the cursor and whether the cursor is on the value column.
    fn row_at(&self, position: Position) -> Option<(usize, bool)> {
        let inner = self.body_area.get().inner(ratatui::layout::Margin { vertical: 1, horizontal: 1 });
        if !inner.contains(position) {
            return None;
        }
        let row = self.scroll_offsets[self.tab].get() + (position.y - inner.y) as usize;
        if row >= self.fields().len() {
            return None;
        }
        let value_x = inner.x + HIGHLIGHT_SYMBOL.chars().count() as u16 + MARK_WIDTH + LABEL_WIDTH + 2 * COLUMN_SPACING;
        Some((row, position.x >= value_x))
    }

    fn on_input_key(&mut self, key: KeyEvent) {
        let Some(input) = self.input.as_mut() else { return };
        match key.code {
            KeyCode::Esc => self.input = None,
            KeyCode::Backspace => {
                input.text.pop();
                input.pristine = false;
            }
            KeyCode::Char(c) => {
                if input.pristine {
                    input.text.clear();
                    input.pristine = false;
                }
                input.text.push(c);
            }
            KeyCode::Enter => {
                let text = self.input.take().map(|i| i.text).unwrap_or_default();
                self.edit(|field, config| field.set_text(config, &text));
            }
            _ => {}
        }
    }

    fn adjust(&mut self, delta: i32) {
        self.edit(|field, config| field.adjust(config, delta));
    }

    /// Applies a change to the selected field, unless it fails or the model refuses the result.
    fn edit(&mut self, change: impl FnOnce(Field, &mut Config) -> Result<()>) {
        let field = self.selected();
        let mut edited = self.edited.clone();
        match change(field, &mut edited).and_then(|()| self.mouse.check(&self.saved, &edited)) {
            Ok(()) => self.edited = edited,
            Err(e) => self.status = (StatusKind::Error, format!("{}: {e:#}", field.label(&self.edited))),
        }
    }

    fn run_request(&mut self, request: Request) {
        let result = match request {
            Request::Apply => self.mouse.write_and_verify(&self.saved, &self.edited).map(|(sections, readback)| {
                self.saved = readback.clone();
                self.edited = readback;
                format!("Written and verified ({})", sections.join(", "))
            }),
            Request::Reload => self.mouse.read_config().map(|config| {
                self.saved = config.clone();
                self.edited = config;
                self.device = read_device(&self.mouse, self.log_battery);
                "Reloaded from the mouse".to_string()
            }),
            Request::SwitchMouse => self.switch_mouse(),
        };
        self.status = match result {
            Ok(message) => (StatusKind::Success, message),
            Err(e) => (StatusKind::Error, format!("{e:#}")),
        };
    }

    fn render(&self, frame: &mut Frame) {
        let [header, tabs, body, help, status] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Min(5),
            Constraint::Length(2),
            Constraint::Length(1),
        ])
        .areas(frame.area());

        self.tabs_area.set(tabs);
        self.body_area.set(body);
        self.render_header(frame, header);
        frame.render_widget(
            Tabs::new(self.tab_titles())
                .select(self.tab)
                .highlight_style(Style::new().fg(Color::Black).bg(Color::Cyan).bold())
                .divider(""),
            tabs,
        );
        self.render_fields(frame, body);
        self.render_help(frame, help);
        self.render_status(frame, status);
        if let Some(input) = &self.input {
            self.render_input(frame, body, input);
        }
    }

    fn render_header(&self, frame: &mut Frame, area: Rect) {
        let d = &self.device;
        let dim = Style::new().fg(Color::DarkGray);
        let mut spans = vec![if d.disconnected {
            Span::styled("Disconnected", Style::new().fg(Color::Red))
        } else {
            Span::raw(link_name(d.link))
        }];
        let mut add = |label: &str, value: Span<'static>| {
            spans.push(Span::styled("  │  ", dim));
            spans.push(Span::styled(format!("{label} "), dim));
            spans.push(value);
        };
        let firmware = d.mouse_firmware.clone().unwrap_or("?".into());
        add(
            "Mouse fw",
            if d.firmware_tested {
                Span::raw(firmware)
            } else {
                Span::styled(format!("{firmware} (untested)"), Style::new().fg(Color::Yellow))
            },
        );
        if let Some(fw) = &d.usb_firmware {
            add(if d.link == Link::Dongle { "Dongle fw" } else { "USB fw" }, Span::raw(fw.clone()));
        }
        if let Some(query) = &self.mouse.model.protocol.battery {
            let battery = match &d.battery {
                Some(b) => {
                    let p = b.percent;
                    let color = if p < 20 { Color::Red } else if p < 50 { Color::Yellow } else { Color::Green };
                    let volts = b.millivolts.map(|mv| mv as f32 / 1000.0);
                    let text = match (volts, b.estimated_percent(d.link, query)) {
                        (Some(volts), Some(estimate)) => format!("{p}% ({volts:.2} V, ≈{estimate}%)"),
                        (Some(volts), None) => format!("{p}% ({volts:.2} V)"),
                        (None, _) => format!("{p}%"),
                    };
                    Span::styled(text, Style::new().fg(color))
                }
                None => Span::raw("?"),
            };
            add("Battery", battery);
        }
        let mut title = vec![format!(" {} ", self.mouse.model.name).bold()];
        if self.connected.len() > 1 {
            let position = self.connected.iter().position(|m| std::ptr::eq(*m, self.mouse.model)).map_or(0, |i| i + 1);
            title.push(Span::styled(format!("{position}/{} · m: next mouse ", self.connected.len()), dim));
        }
        let block = Block::bordered().title(Line::from(title));
        frame.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
    }

    fn render_fields(&self, frame: &mut Frame, area: Rect) {
        let fields = self.fields();
        let row_count = fields.len();
        let rows = fields.into_iter().map(|field| {
            let value = field.value(&self.edited);
            let changed = value != field.value(&self.saved);
            let (mark, value_style) = if changed {
                ("●", Style::new().fg(Color::Yellow).bold())
            } else {
                (" ", Style::new())
            };
            Row::new([Line::from(mark).yellow(), Line::from(field.label(&self.edited)), Line::styled(value, value_style)])
        });
        let widths = [Constraint::Length(MARK_WIDTH), Constraint::Length(LABEL_WIDTH), Constraint::Fill(1)];
        let table = Table::new(rows, widths)
            .column_spacing(COLUMN_SPACING)
            .block(Block::bordered().title(format!(" {} ", self.tabs[self.tab].title)))
            .row_highlight_style(Style::new().bg(Color::DarkGray).add_modifier(Modifier::BOLD))
            .highlight_symbol(HIGHLIGHT_SYMBOL);
        let selected = self.rows[self.tab];
        let offset = &self.scroll_offsets[self.tab];
        let mut state = TableState::new().with_offset(offset.get()).with_selected(Some(selected));
        frame.render_stateful_widget(table, area, &mut state);
        offset.set(state.offset());

        let visible_rows = area.height.saturating_sub(2) as usize;
        if row_count > visible_rows {
            let mut scroll = ScrollbarState::new(row_count).position(selected);
            frame.render_stateful_widget(
                Scrollbar::new(ScrollbarOrientation::VerticalRight),
                area.inner(ratatui::layout::Margin { vertical: 1, horizontal: 0 }),
                &mut scroll,
            );
        }
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        let key = |k: &'static str| Span::styled(k, Style::new().fg(Color::Cyan).bold());
        let pending = self.pending_changes();
        let mut keys = vec![
            key("↑↓"),
            " select  ".into(),
            key("←→"),
            " change  ".into(),
            key("Enter"),
            " edit  ".into(),
            key("Tab/1-9"),
            " page  ".into(),
            key("a"),
            " apply  ".into(),
            key("u"),
            " undo  ".into(),
            key("r"),
            " reload  ".into(),
            key("m"),
            " mouse  ".into(),
            key("q"),
            " quit".into(),
        ];
        if pending > 0 {
            keys.push(Span::styled(format!("   ● {pending} unapplied"), Style::new().fg(Color::Yellow).bold()));
        }
        let hint = Line::styled(format!(" {}", self.selected().hint(&self.edited)), Style::new().fg(Color::DarkGray));
        frame.render_widget(Paragraph::new(vec![Line::from(keys), hint]), area);
    }

    fn render_status(&self, frame: &mut Frame, area: Rect) {
        let (kind, text) = &self.status;
        let color = match kind {
            StatusKind::Info => Color::Gray,
            StatusKind::Success => Color::Green,
            StatusKind::Error => Color::Red,
        };
        frame.render_widget(Paragraph::new(format!(" {text}")).fg(color), area);
    }

    fn render_input(&self, frame: &mut Frame, body: Rect, input: &Input) {
        let width = body.width.saturating_sub(8).min(70);
        let area = Rect::new(body.x + (body.width - width) / 2, body.y + body.height / 2 - 1, width, 3);
        let title = format!(" {} — Enter to set, Esc to cancel ", self.selected().label(&self.edited));
        frame.render_widget(Clear, area);
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(input.text.as_str(), if input.pristine { Style::new().reversed() } else { Style::new() }),
                Span::raw("█"),
            ]))
            .block(Block::bordered().title(title).border_style(Color::Cyan)),
            area,
        );
    }
}
