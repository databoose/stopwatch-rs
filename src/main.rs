use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::widget::text::Wrapping;
use iced::widget::{
    button, column, container, mouse_area, operation, rich_text, row, scrollable, span, stack,
    text, text_input,
};
use iced::{window, Alignment, Border, Color, Element, Font, Length, Subscription, Task, Theme};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{env, fs};

// ---------------------------------------------------------------------------
// Constants / palette
// ---------------------------------------------------------------------------

const MAX_TIMERS: usize = 16; // per tab
const LABEL_INPUT_ID: &str = "label_input"; // shared by timer-label and tab-rename inputs

const GREEN: Color = Color::from_rgb(0.20, 0.80, 0.20);
const BORDER_GRAY: Color = Color::from_rgb(0.50, 0.50, 0.50);
const TEXT_GRAY: Color = Color::from_rgb(0.75, 0.75, 0.75);
const TITLE_GRAY: Color = Color::from_rgb(0.85, 0.85, 0.85);
const DIM_GRAY: Color = Color::from_rgb(0.55, 0.55, 0.55);
const RED: Color = Color::from_rgb(0.90, 0.25, 0.25);

// ---------------------------------------------------------------------------
// Persistence
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize, Deserialize, Debug)]
struct PersistedTimer {
    timer_id: usize,
    elapsed_seconds: u64,
    last_wall_clock: u64, // UNIX timestamp when last saved
    label: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
struct PersistedTab {
    label: Option<String>,
    timers: Vec<PersistedTimer>,
    selected_timer: usize,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
struct PersistedState {
    tabs: Vec<PersistedTab>,
    selected_tab: usize,
    save_timestamp: u64,
}

#[derive(Deserialize)]
struct LegacyPersistedState {
    timers: Vec<PersistedTimer>,
    selected_timer: usize,
    save_timestamp: u64,
}

// corelogic
#[derive(Clone, Debug)]
struct Time {
    second: u16,
    minute: u16,
    hour: u16,
    days: u16,
    // rtc-based drift check fields
    total_seconds: u64,
    start_wall_clock: u64, // UNIX timestamp when timer started/resumed
}

impl Time {
    fn new() -> Self {
        let now = Self::current_unix_time();
        Self {
            second: 0,
            minute: 0,
            hour: 0,
            days: 0,
            total_seconds: 0,
            start_wall_clock: now,
        }
    }

    // calculate elapsed time since last save using wall-clock
    fn from_persisted(persisted: &PersistedTimer, now: u64) -> Self {
        let elapsed_since_save = now.saturating_sub(persisted.last_wall_clock);
        let total_seconds = persisted.elapsed_seconds + elapsed_since_save;
        let original_start = persisted
            .last_wall_clock
            .saturating_sub(persisted.elapsed_seconds);
        let mut time = Self {
            second: 0,
            minute: 0,
            hour: 0,
            days: 0,
            total_seconds,
            start_wall_clock: original_start,
        };
        time.update_display_fields();
        time
    }

    fn current_unix_time() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    }

    fn update_display_fields(&mut self) {
        let total = self.total_seconds;
        self.second = (total % 60) as u16;
        self.minute = ((total / 60) % 60) as u16;
        self.hour = ((total / 3600) % 24) as u16;
        self.days = (total / 86400) as u16;
    }

    fn increment(&mut self) {
        self.total_seconds += 1;
        self.update_display_fields();
    }

    fn to_persisted(&self, timer_id: usize, label: &Option<String>) -> PersistedTimer {
        PersistedTimer {
            timer_id,
            elapsed_seconds: self.total_seconds,
            last_wall_clock: Self::current_unix_time(),
            label: label.clone(),
        }
    }
}

struct Timer {
    time: Time,
    label: Option<String>,
    timer_id: usize,
}

impl Timer {
    fn new(label: Option<String>, timer_id: usize) -> Self {
        Self {
            time: Time::new(),
            label,
            timer_id,
        }
    }

    fn to_persisted(&self) -> PersistedTimer {
        self.time.to_persisted(self.timer_id, &self.label)
    }
}

struct Tab {
    label: Option<String>,
    timers: Vec<Timer>,
    selected_timer: usize,
    next_timer_id: usize,
}

impl Tab {
    fn new(label: Option<String>) -> Self {
        Self {
            label,
            timers: vec![Timer::new(None, 0)],
            selected_timer: 0,
            next_timer_id: 1,
        }
    }

    fn display_label(&self, index: usize) -> String {
        self.label
            .clone()
            .unwrap_or_else(|| format!("Tab {}", index + 1))
    }

    fn add_timer(&mut self) {
        if self.timers.len() < MAX_TIMERS {
            let timer_id = self.next_timer_id;
            self.next_timer_id += 1;
            self.timers.push(Timer::new(None, timer_id));
            self.selected_timer = self.timers.len() - 1;
        }
    }

    fn remove_timer(&mut self) {
        if self.timers.len() > 1 {
            self.timers.remove(self.selected_timer);
            if self.selected_timer >= self.timers.len() {
                self.selected_timer = self.timers.len() - 1;
            }
        }
    }

    fn reset_timer(&mut self) {
        let now = Time::current_unix_time();
        let time = &mut self.timers[self.selected_timer].time;
        time.second = 0;
        time.minute = 0;
        time.hour = 0;
        time.days = 0;
        time.total_seconds = 0;
        time.start_wall_clock = now;
    }

    fn next_timer(&mut self) {
        if !self.timers.is_empty() {
            self.selected_timer = (self.selected_timer + 1) % self.timers.len();
        }
    }

    fn set_timer_label(&mut self, buffer: &str) {
        self.timers[self.selected_timer].label = if buffer.is_empty() {
            None
        } else {
            Some(buffer.to_owned())
        };
    }

    fn to_persisted(&self) -> PersistedTab {
        PersistedTab {
            label: self.label.clone(),
            timers: self.timers.iter().map(Timer::to_persisted).collect(),
            selected_timer: self.selected_timer,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum EditTarget {
    TimerLabel,         // selected timer of the selected tab
    TabLabel(usize),    // a specific tab
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Confirmation {
    Quit,
    CloseTab(usize),
}

struct State {
    tabs: Vec<Tab>,
    selected_tab: usize,
    hovered_tab: Option<usize>,
    editing: Option<EditTarget>,
    input_buffer: String,
    confirm: Option<Confirmation>,
    save_interval_seconds: u64,
    last_save_time: u64,
}

impl State {
    // Used as the iced `boot` fn: returns (State, Task).
    fn new() -> (Self, Task<Message>) {
        let args: Vec<String> = env::args().collect();
        let initial_label = if args.len() == 2 {
            Some(args[1].clone())
        } else {
            None
        };

        let mut first_tab = Tab::new(None);
        first_tab.timers[0].label = initial_label;

        let mut state = Self {
            tabs: vec![first_tab],
            selected_tab: 0,
            hovered_tab: None,
            editing: None,
            input_buffer: String::new(),
            confirm: None,
            save_interval_seconds: 180, // autosave every 3 minutes
            last_save_time: Time::current_unix_time(),
        };

        // try to load persisted state on startup
        if let Ok(Some(persisted)) = Self::load_from_disk() {
            state.resume_from_persisted(persisted);
        }

        (state, Task::none())
    }

    fn current_tab(&self) -> &Tab {
        &self.tabs[self.selected_tab]
    }

    fn current_tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.selected_tab]
    }

    fn cancel_edit(&mut self) {
        self.editing = None;
        self.input_buffer.clear();
    }

    fn select_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.selected_tab = index;
            self.cancel_edit();
        }
    }

    fn add_tab(&mut self) {
        self.tabs.push(Tab::new(None));
        self.selected_tab = self.tabs.len() - 1;
        self.cancel_edit();
    }

    fn close_tab(&mut self, index: usize) {
        if self.tabs.len() > 1 && index < self.tabs.len() {
            self.tabs.remove(index);
            if self.selected_tab > index {
                self.selected_tab -= 1;
            }
            self.selected_tab = self.selected_tab.min(self.tabs.len() - 1);
            self.hovered_tab = None;
            self.cancel_edit();
        }
    }

    fn next_tab(&mut self) {
        self.selected_tab = (self.selected_tab + 1) % self.tabs.len();
        self.cancel_edit();
    }

    fn prev_tab(&mut self) {
        self.selected_tab = (self.selected_tab + self.tabs.len() - 1) % self.tabs.len();
        self.cancel_edit();
    }

    fn start_timer_label_edit(&mut self) {
        self.editing = Some(EditTarget::TimerLabel);
        self.input_buffer.clear();
    }

    fn start_tab_rename(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.editing = Some(EditTarget::TabLabel(index));
            // prefill with the existing custom label (GUI rename convention)
            self.input_buffer = self.tabs[index].label.clone().unwrap_or_default();
        }
    }

    fn commit_edit(&mut self) {
        let buffer = std::mem::take(&mut self.input_buffer);
        match self.editing.take() {
            Some(EditTarget::TimerLabel) => self.current_tab_mut().set_timer_label(&buffer),
            Some(EditTarget::TabLabel(i)) => {
                if let Some(tab) = self.tabs.get_mut(i) {
                    tab.label = if buffer.is_empty() {
                        None
                    } else {
                        Some(buffer)
                    };
                }
            }
            None => {}
        }
    }

    fn get_save_path() -> Result<PathBuf, Box<dyn std::error::Error>> {
        let exe_path = env::current_exe()?;
        let exe_dir = exe_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."));
        Ok(exe_dir.join("timers.toml"))
    }

    fn save_to_disk(&self) -> Result<(), Box<dyn std::error::Error>> {
        let state = PersistedState {
            tabs: self.tabs.iter().map(Tab::to_persisted).collect(),
            selected_tab: self.selected_tab,
            save_timestamp: Time::current_unix_time(),
        };
        let toml_string = toml::to_string_pretty(&state)?;
        let save_path = Self::get_save_path()?;
        fs::write(save_path, toml_string)?;
        Ok(())
    }

    fn load_from_disk() -> Result<Option<PersistedState>, Box<dyn std::error::Error>> {
        let save_path = Self::get_save_path()?;
        if !save_path.exists() {
            return Ok(None);
        }
        let contents = fs::read_to_string(save_path)?;
        if let Ok(state) = toml::from_str::<PersistedState>(&contents) {
            return Ok(Some(state));
        }
        // migrate a pre-tabs save file into a single tab
        let legacy: LegacyPersistedState = toml::from_str(&contents)?;
        Ok(Some(PersistedState {
            tabs: vec![PersistedTab {
                label: None,
                timers: legacy.timers,
                selected_timer: legacy.selected_timer,
            }],
            selected_tab: 0,
            save_timestamp: legacy.save_timestamp,
        }))
    }

    fn resume_from_persisted(&mut self, persisted: PersistedState) {
        let now = Time::current_unix_time();
        self.tabs.clear();
        for p_tab in persisted.tabs {
            let mut next_timer_id = 1;
            let mut timers = Vec::new();
            for p_timer in p_tab.timers {
                next_timer_id = next_timer_id.max(p_timer.timer_id + 1);
                let time = Time::from_persisted(&p_timer, now);
                let mut timer = Timer::new(p_timer.label, p_timer.timer_id);
                timer.time = time;
                timers.push(timer);
            }
            // guard against an empty persisted timer list
            if timers.is_empty() {
                timers.push(Timer::new(None, 0));
            }
            let selected_timer = p_tab.selected_timer.min(timers.len() - 1);
            self.tabs.push(Tab {
                label: p_tab.label,
                timers,
                selected_timer,
                next_timer_id,
            });
        }
        // guard against an empty persisted tab list
        if self.tabs.is_empty() {
            self.tabs.push(Tab::new(None));
        }
        self.selected_tab = persisted.selected_tab.min(self.tabs.len() - 1);
        self.last_save_time = now;
    }

    fn should_save(&self) -> bool {
        let now = Time::current_unix_time();
        now.saturating_sub(self.last_save_time) >= self.save_interval_seconds
    }

    fn mark_saved(&mut self) {
        self.last_save_time = Time::current_unix_time();
    }
}

// ---------------------------------------------------------------------------
// The "hybrid counter": one tick of the per-second counter + wall-clock drift
// check. Same math as the TUI's `hybrid_counter`, minus the interval/lock.
// ---------------------------------------------------------------------------

fn hybrid_counter_tick(time: &mut Time) {
    time.increment();
    if time.total_seconds % 300 == 0 {
        let now = Time::current_unix_time();
        let expected = now.saturating_sub(time.start_wall_clock);
        if expected.abs_diff(time.total_seconds) > 2 {
            println!("timedrift detected");
            // time.total_seconds = expected;
            // time.update_display_fields();
        }
    }
}

// ---------------------------------------------------------------------------
// Messages / update
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Message {
    Tick,
    KeyPressed(Key, Modifiers),
    // tabs
    SelectTab(usize),
    AddTab,
    RequestCloseTab(usize),
    StartTabRename(usize),
    HoverTab(usize),
    UnhoverTab(usize),
    // timers (act on the current tab)
    SelectTimer(usize),
    AddTimer,
    RemoveTimer,
    ResetTimer,
    NextTimer,
    StartLabelEdit,
    // shared label editing
    LabelInput(String),
    CommitLabel,
    CancelLabelEdit,
    // confirmation
    RequestQuit,
    ConfirmAction,
    CancelAction,
    CloseRequested(window::Id),
    Noop,
}

fn update(state: &mut State, message: Message) -> Task<Message> {
    match message {
        Message::Tick => {
            // timers in ALL tabs keep running, including background tabs
            for tab in &mut state.tabs {
                for timer in &mut tab.timers {
                    hybrid_counter_tick(&mut timer.time);
                }
            }
            // auto-save periodically
            if state.should_save() {
                if let Err(e) = state.save_to_disk() {
                    eprintln!("Warning: Failed to save state: {}", e);
                } else {
                    state.mark_saved();
                }
            }
            Task::none()
        }
        Message::KeyPressed(key, modifiers) => handle_key(state, key, modifiers),
        Message::SelectTab(i) => {
            if state.confirm.is_none() {
                state.select_tab(i);
            }
            Task::none()
        }
        Message::AddTab => {
            if state.confirm.is_none() {
                state.add_tab();
            }
            Task::none()
        }
        Message::RequestCloseTab(i) => {
            if state.confirm.is_none() && state.tabs.len() > 1 {
                state.confirm = Some(Confirmation::CloseTab(i));
            }
            Task::none()
        }
        Message::StartTabRename(i) => {
            if state.confirm.is_none() {
                state.start_tab_rename(i);
                return operation::focus(LABEL_INPUT_ID);
            }
            Task::none()
        }
        Message::HoverTab(i) => {
            state.hovered_tab = Some(i);
            Task::none()
        }
        Message::UnhoverTab(i) => {
            // only clear if we're still hovering this tab (enter/exit event
            // ordering between adjacent tabs is not guaranteed)
            if state.hovered_tab == Some(i) {
                state.hovered_tab = None;
            }
            Task::none()
        }
        Message::SelectTimer(i) => {
            if state.confirm.is_none() && i < state.current_tab().timers.len() {
                state.cancel_edit();
                state.current_tab_mut().selected_timer = i;
            }
            Task::none()
        }
        Message::AddTimer => {
            state.current_tab_mut().add_timer();
            Task::none()
        }
        Message::RemoveTimer => {
            state.current_tab_mut().remove_timer();
            Task::none()
        }
        Message::ResetTimer => {
            state.current_tab_mut().reset_timer();
            Task::none()
        }
        Message::NextTimer => {
            state.current_tab_mut().next_timer();
            Task::none()
        }
        Message::StartLabelEdit => {
            state.start_timer_label_edit();
            operation::focus(LABEL_INPUT_ID)
        }
        Message::LabelInput(s) => {
            state.input_buffer = s;
            Task::none()
        }
        Message::CommitLabel => {
            state.commit_edit();
            Task::none()
        }
        Message::CancelLabelEdit => {
            state.cancel_edit();
            Task::none()
        }
        Message::RequestQuit => {
            state.confirm = Some(Confirmation::Quit);
            Task::none()
        }
        Message::CancelAction => {
            state.confirm = None;
            Task::none()
        }
        Message::ConfirmAction => match state.confirm.take() {
            Some(Confirmation::Quit) => {
                if let Err(err) = state.save_to_disk() {
                    eprintln!("failed to save file : {}", err);
                }
                iced::exit()
            }
            Some(Confirmation::CloseTab(i)) => {
                state.close_tab(i);
                Task::none()
            }
            None => Task::none(),
        },
        Message::CloseRequested(id) => {
            // save on window close (the X button)
            let _ = state.save_to_disk();
            window::close(id)
        }
        Message::Noop => Task::none(),
    }
}

fn handle_key(state: &mut State, key: Key, modifiers: Modifiers) -> Task<Message> {
    // Confirmation overlay: only Y / N respond.
    if state.confirm.is_some() {
        if let Key::Character(c) = key {
            match c.as_str() {
                "y" | "Y" => return update(state, Message::ConfirmAction),
                "n" | "N" => return update(state, Message::CancelAction),
                _ => {}
            }
        }
        return Task::none();
    }

    // Label editing: the text_input handles typing/Enter; Esc cancels.
    if state.editing.is_some() {
        if matches!(key, Key::Named(Named::Escape)) {
            state.cancel_edit();
        }
        return Task::none();
    }

    // Ctrl (Cmd on macOS) shortcuts.
    if modifiers.command() {
        if matches!(key, Key::Named(Named::Tab)) {
            if modifiers.shift() {
                state.prev_tab();
            } else {
                state.next_tab();
            }
            return Task::none();
        }
        if let Key::Character(c) = key {
            match c.as_str() {
                "q" => state.confirm = Some(Confirmation::Quit),
                "t" => state.add_tab(),
                "w" => {
                    if state.tabs.len() > 1 {
                        state.confirm = Some(Confirmation::CloseTab(state.selected_tab));
                    }
                }
                "a" => state.current_tab_mut().add_timer(),
                "d" => state.current_tab_mut().remove_timer(),
                "r" => state.current_tab_mut().reset_timer(),
                other => {
                    if let Ok(n) = other.parse::<usize>() {
                        if (1..=9).contains(&n) {
                            state.select_tab(n - 1);
                        }
                    }
                }
            }
        }
        return Task::none();
    }

    match key {
        Key::Character(c) if c.as_str() == "l" => {
            state.start_timer_label_edit();
            return operation::focus(LABEL_INPUT_ID);
        }
        Key::Named(Named::F2) => {
            state.start_tab_rename(state.selected_tab);
            return operation::focus(LABEL_INPUT_ID);
        }
        Key::Named(Named::Tab) => state.current_tab_mut().next_timer(),
        _ => {}
    }
    Task::none()
}

// ---------------------------------------------------------------------------
// Subscriptions
// ---------------------------------------------------------------------------

fn subscription(_state: &State) -> Subscription<Message> {
    Subscription::batch([
        // one shared 1s tick drives every timer in every tab
        iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick),
        // keyboard::listen yields events no widget consumed
        keyboard::listen().map(|event| match event {
            keyboard::Event::KeyPressed { key, modifiers, .. } => {
                Message::KeyPressed(key, modifiers)
            }
            _ => Message::Noop,
        }),
        window::close_events().map(Message::CloseRequested),
    ])
}

// ---------------------------------------------------------------------------
// View
// ---------------------------------------------------------------------------

fn view(state: &State) -> Element<'_, Message> {
    let main = column![tab_bar(state), timer_grid(state)]
        .width(Length::Fill)
        .height(Length::Fill);

    let Some(confirm) = state.confirm else {
        return main.into();
    };

    // dimmed backdrop
    let backdrop = container("")
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.6).into()),
            ..Default::default()
        });

    let question = match confirm {
        Confirmation::Quit => "Are you sure?".to_string(),
        Confirmation::CloseTab(i) => format!(
            "Close \"{}\"? Its timers will be lost.",
            truncate(&state.tabs[i].display_label(i), 32)
        ),
    };

    let prompt = rich_text![
        span(question).color(TEXT_GRAY),
        span("  Y").color(GREEN),
        span("/").color(TEXT_GRAY),
        span("N").color(RED),
    ]
    .on_link_click(iced::never)
    .size(18.0);

    let dialog = container(
        column![
            prompt,
            row![
                button(text("Yes (Y)"))
                    .padding(8.0)
                    .on_press(Message::ConfirmAction),
                button(text("No (N)"))
                    .padding(8.0)
                    .on_press(Message::CancelAction),
            ]
            .spacing(12.0),
        ]
        .spacing(16.0)
        .align_x(Alignment::Center),
    )
    .padding(24.0)
    .max_width(420.0)
    .style(|theme: &Theme| container::Style {
        background: Some(theme.palette().background.into()),
        border: Border {
            color: BORDER_GRAY,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    });

    let overlay = container(dialog)
        .width(Length::Fill)
        .height(Length::Fill)
        .center(Length::Fill);

    stack![main, backdrop, overlay].into()
}

fn tab_bar(state: &State) -> Element<'_, Message> {
    let mut bar = row![].spacing(4.0).align_y(Alignment::Center);
    for i in 0..state.tabs.len() {
        bar = bar.push(tab_widget(state, i));
    }

    // "+" new tab
    let new_tab = mouse_area(
        container(text("+").size(16.0).color(DIM_GRAY)).padding([4.0, 10.0]),
    )
    .on_press(Message::AddTab);
    bar = bar.push(new_tab);

    // unlimited tabs: the strip scrolls horizontally when it overflows
    let bar = scrollable(bar)
        .horizontal()
        .width(Length::Fill)
        .height(Length::Shrink);

    container(bar)
        .padding([6.0, 8.0])
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(Color::from_rgba(1.0, 1.0, 1.0, 0.02).into()),
            ..Default::default()
        })
        .into()
}

fn tab_widget(state: &State, i: usize) -> Element<'_, Message> {
    let tab = &state.tabs[i];
    let selected = i == state.selected_tab;
    let hovered = state.hovered_tab == Some(i);

    // inline rename: the tab face becomes a text input
    if state.editing == Some(EditTarget::TabLabel(i)) {
        return container(
            text_input("Tab name…", &state.input_buffer)
                .id(LABEL_INPUT_ID)
                .on_input(Message::LabelInput)
                .on_submit(Message::CommitLabel)
                .size(14.0)
                .width(Length::Fixed(140.0)),
        )
        .padding([4.0, 8.0])
        .style(move |_| tab_face_style(true, false))
        .into();
    }

    let mut content = row![text(truncate(&tab.display_label(i), 24))
        .size(14.0)
        .color(if selected { TITLE_GRAY } else { DIM_GRAY })]
    .spacing(8.0)
    .align_y(Alignment::Center);

    if selected {
        content = content.push(
            mouse_area(text("✎").size(13.0).color(DIM_GRAY))
                .on_press(Message::StartTabRename(i)),
        );
        if state.tabs.len() > 1 {
            content = content.push(
                mouse_area(text("×").size(16.0).color(DIM_GRAY))
                    .on_press(Message::RequestCloseTab(i)),
            );
        }
    }

    // inner ✎/× areas capture their own clicks, so selecting doesn't fire
    mouse_area(
        container(content)
            .padding([5.0, 10.0])
            .style(move |_| tab_face_style(selected, hovered)),
    )
    .on_press(Message::SelectTab(i))
    .on_enter(Message::HoverTab(i))
    .on_exit(Message::UnhoverTab(i))
    .into()
}

fn tab_face_style(selected: bool, hovered: bool) -> container::Style {
    container::Style {
        background: if selected {
            Some(Color::from_rgba(1.0, 1.0, 1.0, 0.08).into())
        } else if hovered {
            Some(Color::from_rgba(1.0, 1.0, 1.0, 0.04).into())
        } else {
            None
        },
        border: Border {
            color: if selected { GREEN } else { Color::TRANSPARENT },
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        s.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    }
}

// Mirrors `get_layout_areas`: 1 -> full, 2 -> horizontal split,
// otherwise ceil(sqrt(n)) columns with the last row stretching to fill.
fn timer_grid(state: &State) -> Element<'_, Message> {
    let n = state.current_tab().timers.len();

    if n <= 1 {
        return timer_cell(state, 0);
    }

    if n == 2 {
        return row![timer_cell(state, 0), timer_cell(state, 1)]
            .spacing(0.0)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    }

    let cols = (n as f64).sqrt().ceil() as usize;
    let rows = n.div_ceil(cols);

    let mut grid = column![].spacing(0.0).width(Length::Fill).height(Length::Fill);
    for r in 0..rows {
        let start = r * cols;
        let row_cols = (n - start).min(cols);
        let mut row = row![].spacing(0.0).width(Length::Fill).height(Length::FillPortion(1));
        for i in start..start + row_cols {
            row = row.push(timer_cell(state, i));
        }
        grid = grid.push(row);
    }
    grid.into()
}

fn timer_cell(state: &State, index: usize) -> Element<'_, Message> {
    let tab = state.current_tab();
    let timer = &tab.timers[index];
    let selected = index == tab.selected_timer;
    let border_color = if selected { GREEN } else { BORDER_GRAY };

    let content: Element<'_, Message> =
        if state.editing == Some(EditTarget::TimerLabel) && selected {
            text_input("Label…", &state.input_buffer)
                .id(LABEL_INPUT_ID)
                .on_input(Message::LabelInput)
                .on_submit(Message::CommitLabel)
                .align_x(Alignment::Center)
                .size(18.0)
                .width(Length::Fill)
                .into()
        } else {
            let t = &timer.time;
            let time_str = format!("{}d:{}h:{}m:{}s", t.days, t.hour, t.minute, t.second);
            let mut col = column![text(time_str)
                .size(30.0)
                .font(Font::MONOSPACE)
                .color(TEXT_GRAY)]
            .spacing(8.0)
            .align_x(Alignment::Center);

            if let Some(label) = &timer.label {
                col = col.push(
                    text(label.clone())
                        .size(16.0)
                        .color(TEXT_GRAY)
                        .width(Length::Fill)
                        .align_x(Alignment::Center)
                        .wrapping(Wrapping::WordOrGlyph),
                );
            }
            col.into()
        };

    // bordered box, content centered
    let body = container(content)
        .padding(16.0)
        .center(Length::Fill)
        .style(move |_| container::Style {
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        });

    // timer title
    let title = container(
        text(format!(" Timer {} ", index + 1))
            .size(14.0)
            .color(TITLE_GRAY),
    )
    .padding([0.0, 6.0])
    .style(|theme: &Theme| container::Style {
        background: Some(theme.palette().background.into()),
        ..Default::default()
    });
    let title_overlay = container(title).padding([0.0, 10.0]);

    let cell = stack![body, title_overlay]
        .width(Length::Fill)
        .height(Length::Fill);

    // click to select
    mouse_area(cell)
        .on_press(Message::SelectTimer(index))
        .into()
}

fn main() -> iced::Result {
    iced::application(State::new, update, view)
        .title(|state: &State| {
            format!(
                "Stopwatch — {}",
                state.current_tab().display_label(state.selected_tab)
            )
        })
        .subscription(subscription)
        .theme(Theme::Dark)
        .window_size(iced::Size::new(960.0, 640.0))
        .centered()
        // handle close ourselves so we can save first (see Message::CloseRequested)
        .exit_on_close_request(false)
        .run()
}