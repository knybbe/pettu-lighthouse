//! Pettu Lighthouse — guide boats through a stormy archipelago night.

mod audio;
mod daily;
mod joystick;
mod levels;
mod platform;
mod render;
mod sim;
mod ui;

use macroquad::miniquad;
use macroquad::prelude::*;

use audio::{Audio, Sfx};
use daily::DailyBest;
use joystick::{Joystick, Side};
use levels::{level, LEVEL_COUNT, LIGHTHOUSE};
use render::{Effects, LightParams, Renderer, View};
use sim::{Autopilot, BeamInput, BoatState, Outcome, SimEvent, World};
use ui::{Align, Pointer, Ui, GOLD, INK, INK_DIM, RED};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const GIT_SHA: &str = env!("PETTU_GIT_SHA");
const SAVE_KEY: &str = "pettu-lighthouse-progress-v1";
const MUTE_KEY: &str = "pettu-lighthouse-muted";
/// World rect that must always be visible during play.
const FOCUS: Rect = Rect { x: -4.0, y: -4.0, w: levels::CORE + 8.0, h: levels::CORE + 8.0 };

// Accessibility action codes shared with JS via `pettu_sync` / `pettu_action`.
const ACT_START: i32 = 1;
const ACT_PLAY: i32 = 2;
const ACT_DAILY: i32 = 3;
const ACT_PAUSE: i32 = 4;
const ACT_RESUME: i32 = 5;
const ACT_MUTE: i32 = 6;
const ACT_RETRY: i32 = 7;
const ACT_MAP: i32 = 8;
const ACT_NEXT: i32 = 9;
const ACT_SHARE: i32 = 10;
const ACT_JOYSTICK: i32 = 11;

/// Font size (CSS px) of the first-play "saved" / "wrecks" HUD labels.
const HUD_LABEL: f32 = 18.0;

fn campaign_is_new_best(won: bool, saved: usize, stars: u8, prev_stars: u8) -> bool {
    won && saved > 0 && stars > prev_stars
}

fn window_conf() -> Conf {
    Conf {
        window_title: "Pettu Lighthouse".to_string(),
        window_width: 1280,
        window_height: 800,
        high_dpi: true,
        sample_count: 1,
        ..Default::default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Title,
    Map,
    Level,
}

struct Progress {
    stars: [u8; LEVEL_COUNT],
}

impl Progress {
    fn load() -> Self {
        let mut stars = [0u8; LEVEL_COUNT];
        if let Some(s) = platform::store_get(SAVE_KEY) {
            for (i, v) in s.trim().split(',').take(LEVEL_COUNT).enumerate() {
                stars[i] = v.trim().parse::<u8>().unwrap_or(0).min(3);
            }
        }
        Progress { stars }
    }
    fn save(&self) {
        let s: Vec<String> = self.stars.iter().map(|v| v.to_string()).collect();
        platform::store_set(SAVE_KEY, &s.join(","));
    }
    /// Highest unlocked level (1-based).
    fn unlocked(&self) -> usize {
        let done = self.stars.iter().take_while(|&&s| s > 0).count();
        (done + 1).min(LEVEL_COUNT)
    }
}

struct Pop {
    at: Vec2,
    t: f32,
    text: &'static str,
    color: Color,
}

#[derive(Clone, Debug)]
enum PlayMode {
    Campaign(usize),
    Daily { date: String, seed: u32, hash: u32 },
}

struct Play {
    world: World,
    fx: Effects,
    mode: PlayMode,
    paused: bool,
    intro_t: f32,
    beam_travel: f32,
    hint_t: f32,
    shake: f32,
    pops: Vec<Pop>,
    log_t: f32,
    end_t: f32,
    result_logged: bool,
    new_best: bool,
    first_play: bool,
}

impl Play {
    fn new_campaign(n: usize, first_play: bool) -> Self {
        Play {
            world: World::new(level(n)),
            fx: Effects::default(),
            mode: PlayMode::Campaign(n),
            paused: false,
            intro_t: 0.0,
            beam_travel: 0.0,
            hint_t: 0.0,
            shake: 0.0,
            pops: Vec::new(),
            log_t: 0.0,
            end_t: 0.0,
            result_logged: false,
            new_best: false,
            first_play,
        }
    }

    fn new_daily(date: &str, first_play: bool) -> Self {
        let dl = daily::daily_level(date);
        Play {
            world: World::new(dl.level),
            fx: Effects::default(),
            mode: PlayMode::Daily { date: dl.date, seed: dl.seed, hash: dl.layout_hash },
            paused: false,
            intro_t: 0.0,
            beam_travel: 0.0,
            hint_t: 0.0,
            shake: 0.0,
            pops: Vec::new(),
            log_t: 0.0,
            end_t: 0.0,
            result_logged: false,
            new_best: false,
            first_play,
        }
    }

    fn level_no(&self) -> usize {
        match self.mode {
            PlayMode::Campaign(n) => n,
            PlayMode::Daily { .. } => 0,
        }
    }
}

struct Demo {
    world: World,
    fx: Effects,
    pilot: Autopilot,
}

impl Demo {
    fn new() -> Self {
        let mut l = level(2);
        l.rain = 0.6;
        Demo { world: World::new(l), fx: Effects::default(), pilot: Autopilot::new() }
    }
}

struct App {
    screen: Screen,
    progress: Progress,
    daily_date: String,
    daily_best: Option<DailyBest>,
    jump_daily: bool,
    audio: Audio,
    renderer: Renderer,
    debug: bool,
    jump: Option<usize>,
    demo: Demo,
    play: Option<Play>,
    map_sel: usize,
    press_at: Option<Vec2>,
    last_mouse: Vec2,
    pointer_aim: bool,
    time: f32,
    ready_sent: bool,
    ui: Ui,
    events: Vec<SimEvent>,
    ui_sig: String,
    a11y_sig: String,
    a11y_announce: Option<String>,
    /// (code, arg, canvas control id) for the current hidden buttons.
    a11y_ids: Vec<(i32, i32, String)>,
    focus_sig: String,
    joy: Joystick,
    /// Touch input seen last (joystick aiming); false after real mouse use.
    touch_mode: bool,
    input_sub: usize,
    /// Touch id acting as the UI pointer (never the joystick touch).
    ui_touch: Option<u64>,
    touch_pos: Vec2,
    joy_sig: String,
}

/// Collects raw touch events (in order) and notices real mouse use.
#[derive(Default)]
struct InputCollector {
    touches: Vec<(miniquad::TouchPhase, u64, f32, f32)>,
    mouse: bool,
}

impl miniquad::EventHandler for InputCollector {
    fn update(&mut self) {}
    fn draw(&mut self) {}
    fn touch_event(&mut self, phase: miniquad::TouchPhase, id: u64, x: f32, y: f32) {
        self.touches.push((phase, id, x, y));
    }
    fn mouse_motion_event(&mut self, _x: f32, _y: f32) {
        self.mouse = true;
    }
    fn mouse_button_down_event(&mut self, _b: miniquad::MouseButton, _x: f32, _y: f32) {
        self.mouse = true;
    }
}

fn dlog(debug: bool, json: &str) {
    if debug {
        platform::log(&format!("PETTU {json}"));
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

impl App {
    fn new() -> Self {
        let debug = platform::query_int("debug").unwrap_or(0) > 0;
        let jump = platform::query_int("level").map(|v| (v as usize).clamp(1, LEVEL_COUNT));
        let daily_param = platform::query_str("daily");
        let jump_daily = daily_param.is_some();
        let daily_date = daily_param
            .as_deref()
            .and_then(daily::parse_date_override)
            .unwrap_or_else(daily::today_utc_string);
        let daily_best = DailyBest::load_for(&daily_date);
        let muted = platform::store_get(MUTE_KEY).is_some_and(|s| s.trim() == "1");
        let progress = Progress::load();
        let map_sel = progress.unlocked();
        App {
            screen: Screen::Title,
            progress,
            daily_date,
            daily_best,
            jump_daily,
            audio: Audio::new(muted),
            renderer: Renderer::new(),
            debug,
            jump,
            demo: Demo::new(),
            play: None,
            map_sel,
            press_at: None,
            last_mouse: vec2(-1.0, -1.0),
            pointer_aim: false,
            time: 0.0,
            ready_sent: false,
            ui: Ui::new(Pointer {
                pos: Vec2::ZERO,
                down: false,
                pressed: false,
                released: false,
                press_at: None,
                consumed: false,
            }),
            events: Vec::new(),
            ui_sig: String::new(),
            a11y_sig: String::new(),
            a11y_announce: None,
            a11y_ids: Vec::new(),
            focus_sig: String::new(),
            joy: Joystick::new(Side::parse(&platform::store_get(joystick::SIDE_KEY).unwrap_or_default())),
            touch_mode: platform::coarse_pointer(),
            input_sub: {
                simulate_mouse_with_touch(false);
                macroquad::input::utils::register_input_subscriber()
            },
            ui_touch: None,
            touch_pos: vec2(-1000.0, -1000.0),
            joy_sig: String::new(),
        }
    }

    fn is_first_play(&self) -> bool {
        self.progress.stars.iter().all(|&s| s == 0) && self.daily_best.is_none()
    }

    fn set_screen(&mut self, s: Screen) {
        self.screen = s;
        let level = self.play.as_ref().map(|p| p.level_no()).unwrap_or(0);
        let stars: Vec<String> = self.progress.stars.iter().map(|v| v.to_string()).collect();
        let name = match s {
            Screen::Title => "title",
            Screen::Map => "map",
            Screen::Level => "level",
        };
        let extra = match self.play.as_ref().filter(|_| s == Screen::Level).map(|p| &p.mode) {
            Some(PlayMode::Daily { date, seed, hash }) => {
                format!(r#","daily":true,"date":"{date}","seed":{seed},"hash":"{hash:08x}""#)
            }
            _ => String::new(),
        };
        dlog(
            self.debug,
            &format!(
                r#"{{"ev":"state","screen":"{name}","level":{level},"unlocked":{},"stars":[{}]{extra}}}"#,
                self.progress.unlocked(),
                stars.join(",")
            ),
        );
    }

    fn daily_button_label(&self) -> String {
        if let Some(best) = self.daily_best.as_ref().filter(|b| b.saved > 0) {
            format!("Daily Storm · {} · {}/{}", self.daily_date, best.saved, best.total)
        } else {
            format!("Daily Storm · {}", self.daily_date)
        }
    }

    /// Draw a Daily Storm button (with mini stars on the right when already played today).
    fn daily_button(u: &mut Ui, r: Rect, label: &str, best: Option<&DailyBest>) -> bool {
        if let Some(b) = best.filter(|b| b.stars > 0) {
            u.buttons.push(("daily".to_string(), r));
            let hot = r.contains(u.p.pos);
            let pressed_inside = u.p.press_at.is_some_and(|s| r.contains(s));
            if u.p.pressed && hot {
                u.p.consumed = true;
            }
            let active = pressed_inside && u.p.down;
            let bw = (2.0 * u.k).round();
            let fill = if active || (hot && !u.p.down) { ui::ACCENT_HOT } else { ui::ACCENT };
            draw_rectangle(r.x, r.y, r.w, r.h, fill);
            draw_rectangle_lines(r.x, r.y, r.w, r.h, bw, if active { GOLD } else { ui::ACCENT_HOT });
            let star_r = (5.0 * u.k).min(r.h * 0.14);
            let stars_w = star_r * 7.6;
            let text_w = (r.w - stars_w - 22.0).max(40.0);
            let base = (u.text_size(label, 10.0).x / 10.0).max(0.5);
            let size = (r.h * 0.40).min(18.0 * u.k).min(text_w / base).max(11.0);
            u.text(label, r.x + 12.0, r.y + r.h / 2.0, size, ui::ACCENT_INK, Align::Left);
            let scx = r.right() - stars_w * 0.5 - 8.0;
            let scy = r.y + r.h / 2.0;
            for i in 0..3u8 {
                let x = scx + (i as f32 - 1.0) * star_r * 2.3;
                let c = if i < b.stars { ui::ACCENT_INK } else { Color::new(0.03, 0.055, 0.10, 0.28) };
                ui::icon_star(x, scy, star_r, c);
            }
            u.p.released && hot && pressed_inside
        } else {
            u.button_primary("daily", r, label)
        }
    }

    /// Debug: export button rects (CSS px) whenever the set changes.
    fn log_buttons(&mut self) {
        let list: Vec<String> = self
            .ui
            .buttons
            .iter()
            .map(|(id, r)| format!(r#"{{"id":"{id}","x":{:.0},"y":{:.0},"w":{:.0},"h":{:.0}}}"#, r.x, r.y, r.w, r.h))
            .collect();
        let sig = list.join(",");
        if sig != self.ui_sig {
            dlog(true, &format!(r#"{{"ev":"ui","screen":"{:?}","buttons":[{sig}]}}"#, self.screen));
            self.ui_sig = sig;
        }
    }

    fn start_level(&mut self, n: usize) {
        let p = Play::new_campaign(n, self.is_first_play());
        let msg = format!("Level {}: {}. {}", n, p.world.level.name, p.world.level.intro);
        self.play = Some(p);
        self.map_sel = n;
        self.pointer_aim = false;
        self.joy.reset_aim();
        self.audio.play(Sfx::Click);
        self.a11y_announce = Some(msg);
        self.set_screen(Screen::Level);
    }

    fn start_daily(&mut self) {
        let p = Play::new_daily(&self.daily_date, self.is_first_play());
        if let PlayMode::Daily { date, seed, hash } = &p.mode {
            dlog(
                self.debug,
                &format!(
                    r#"{{"ev":"daily","date":"{date}","seed":{seed},"hash":"{hash:08x}","boats":{},"fog":{:.2}}}"#,
                    p.world.total_boats(),
                    p.world.level.fog
                ),
            );
        }
        let msg = format!("Daily Storm {}. {}", self.daily_date, p.world.level.intro);
        self.play = Some(p);
        self.pointer_aim = false;
        self.joy.reset_aim();
        self.audio.play(Sfx::Click);
        self.a11y_announce = Some(msg);
        self.set_screen(Screen::Level);
    }

    fn trigger_daily_share(&mut self, p: &Play) {
        if let PlayMode::Daily { date, .. } = &p.mode {
            let won = p.world.outcome == Outcome::Won;
            let stars = if won { p.world.stars() } else { 0 };
            let results = daily::boat_results(&p.world);
            let txt = daily::share_text(date, &results, won, stars, p.world.time);
            platform::share(&txt);
            self.audio.play(Sfx::Click);
            dlog(self.debug, &format!(r#"{{"ev":"share","text":"{}"}}"#, json_escape(&txt)));
        }
    }

    fn toggle_mute(&mut self) {
        let m = !self.audio.muted;
        self.audio.set_muted(m);
        platform::store_set(MUTE_KEY, if m { "1" } else { "0" });
        self.audio.play(Sfx::Click);
    }

    fn joy_label(&self) -> String {
        format!("Joystick: {}", self.joy.side.name())
    }

    fn toggle_joy_side(&mut self) {
        self.joy.side = self.joy.side.flip();
        platform::store_set(joystick::SIDE_KEY, self.joy.side.name());
        self.audio.play(Sfx::Click);
        self.a11y_announce = Some(format!("Joystick on the {}.", self.joy.side.name()));
        dlog(self.debug, &format!(r#"{{"ev":"joyside","side":"{}"}}"#, self.joy.side.name()));
    }

    fn apply_a11y_actions(&mut self) {
        for (code, arg) in platform::take_actions() {
            match code {
                ACT_MUTE => self.toggle_mute(),
                ACT_JOYSTICK => self.toggle_joy_side(),
                ACT_START if self.screen == Screen::Title => {
                    self.audio.start();
                    if self.jump_daily {
                        self.jump_daily = false;
                        self.start_daily();
                    } else if let Some(n) = self.jump.take() {
                        self.start_level(n);
                    } else {
                        self.audio.play(Sfx::Click);
                        self.map_sel = self.progress.unlocked();
                        self.set_screen(Screen::Map);
                    }
                }
                ACT_DAILY if matches!(self.screen, Screen::Title | Screen::Map) => {
                    self.audio.start();
                    self.jump_daily = false;
                    self.start_daily();
                }
                ACT_PLAY if self.screen == Screen::Map => {
                    let unlocked = self.progress.unlocked();
                    let target = if arg > 0 && (arg as usize) <= unlocked { arg as usize } else { self.map_sel };
                    self.start_level(target);
                }
                ACT_PAUSE if self.screen == Screen::Level => {
                    if let Some(p) = self.play.as_mut() {
                        if p.world.outcome == Outcome::Playing && !p.paused {
                            p.paused = true;
                            self.audio.play(Sfx::Click);
                            self.a11y_announce = Some("Game paused.".to_string());
                            dlog(self.debug, r#"{"ev":"pause","paused":true}"#);
                        }
                    }
                }
                ACT_RESUME if self.screen == Screen::Level => {
                    if let Some(p) = self.play.as_mut() {
                        if p.paused {
                            p.paused = false;
                            self.audio.play(Sfx::Click);
                            self.a11y_announce = Some("Game resumed.".to_string());
                            dlog(self.debug, r#"{"ev":"pause","paused":false}"#);
                        }
                    }
                }
                ACT_RETRY if self.screen == Screen::Level => {
                    if let Some(mode) = self.play.as_ref().map(|p| p.mode.clone()) {
                        match mode {
                            PlayMode::Campaign(n) => self.start_level(n),
                            PlayMode::Daily { .. } => self.start_daily(),
                        }
                    }
                }
                ACT_MAP if self.screen == Screen::Level => {
                    self.audio.play(Sfx::Click);
                    self.map_sel = self.progress.unlocked();
                    self.set_screen(Screen::Map);
                }
                ACT_NEXT if self.screen == Screen::Level => {
                    if let Some(p) = self.play.as_ref() {
                        if let PlayMode::Campaign(n) = p.mode {
                            if p.world.outcome == Outcome::Won && n < LEVEL_COUNT {
                                self.start_level((n + 1).min(LEVEL_COUNT));
                            }
                        }
                    }
                }
                ACT_SHARE if self.screen == Screen::Level => {
                    if let Some(p) = self.play.take() {
                        if p.world.outcome != Outcome::Playing {
                            self.trigger_daily_share(&p);
                        }
                        self.play = Some(p);
                    }
                }
                _ => {}
            }
        }
    }

    fn sync_a11y(&mut self) {
        let snd = if self.audio.muted { "Sound: off" } else { "Sound: on" };
        let joy = self.joy_label();
        let b = |label: &str, code: i32, arg: i32, id: &str| (label.to_string(), code, arg, id.to_string());
        let (screen_name, buttons): (&str, Vec<(String, i32, i32, String)>) = match self.screen {
            Screen::Title => (
                "title",
                vec![
                    b("Play", ACT_START, 0, "start"),
                    b(&self.daily_button_label(), ACT_DAILY, 0, "daily"),
                    b(snd, ACT_MUTE, 0, "mute"),
                    b(&joy, ACT_JOYSTICK, 0, "joyside"),
                ],
            ),
            Screen::Map => {
                let mut btns = vec![b("Play", ACT_PLAY, 0, "Play")];
                let unlocked = self.progress.unlocked();
                for num in 1..=unlocked {
                    btns.push(b(&format!("Play level {num}"), ACT_PLAY, num as i32, &format!("node{num}")));
                }
                btns.push(b(&self.daily_button_label(), ACT_DAILY, 0, "daily"));
                btns.push(b(snd, ACT_MUTE, 0, "mute"));
                ("map", btns)
            }
            Screen::Level => match self.play.as_ref() {
                Some(p) if p.paused => (
                    "pause",
                    vec![
                        b("Resume", ACT_RESUME, 0, "Resume"),
                        b("Retry", ACT_RETRY, 0, "Retry"),
                        b("Map", ACT_MAP, 0, "Map"),
                        b(snd, ACT_MUTE, 0, "sound"),
                        b(&joy, ACT_JOYSTICK, 0, "joyside"),
                    ],
                ),
                Some(p) if p.world.outcome != Outcome::Playing && p.end_t > 1.4 => {
                    let mut btns = Vec::new();
                    match p.mode {
                        PlayMode::Daily { .. } => {
                            btns.push(b("Share", ACT_SHARE, 0, "Share"));
                            btns.push(b("Retry", ACT_RETRY, 0, "Retry"));
                            btns.push(b("Map", ACT_MAP, 0, "Map"));
                        }
                        PlayMode::Campaign(level_no) => {
                            btns.push(b("Retry", ACT_RETRY, 0, "Retry"));
                            btns.push(b("Map", ACT_MAP, 0, "Map"));
                            if p.world.outcome == Outcome::Won && level_no < LEVEL_COUNT {
                                btns.push(b("Next", ACT_NEXT, 0, "Next"));
                            }
                        }
                    }
                    btns.push(b(snd, ACT_MUTE, 0, "mute"));
                    ("result", btns)
                }
                _ => ("level", vec![b("Pause", ACT_PAUSE, 0, "pause"), b(snd, ACT_MUTE, 0, "mute")]),
            },
        };

        let btns_json: Vec<String> = buttons
            .iter()
            .map(|(label, code, arg, id)| {
                format!(r#"{{"label":"{}","code":{code},"arg":{arg},"id":"{id}"}}"#, json_escape(label))
            })
            .collect();
        self.a11y_ids = buttons.into_iter().map(|(_, c, a, id)| (c, a, id)).collect();
        let sig = format!(r#""screen":"{screen_name}","buttons":[{}]"#, btns_json.join(","));
        let announce = self.a11y_announce.take();
        if sig != self.a11y_sig || announce.is_some() {
            self.a11y_sig = sig.clone();
            let extra = match announce {
                Some(msg) => format!(r#","announce":"{}""#, json_escape(&msg)),
                None => String::new(),
            };
            platform::sync(&format!("{{{sig}{extra}}}"));
        }
    }

    /// Draw a keyboard focus ring on the canvas control matching the focused
    /// hidden accessibility button, and report it in debug telemetry.
    fn draw_focus(&mut self) {
        let focus = platform::focused().and_then(|(c, a)| {
            let id = self.a11y_ids.iter().find(|(ic, ia, _)| *ic == c && *ia == a).map(|(_, _, id)| id.clone())?;
            let r = self.ui.buttons.iter().rev().find(|(bid, _)| *bid == id).map(|(_, r)| *r)?;
            Some((id, r, c, a))
        });
        if let Some((_, r, _, _)) = &focus {
            ui::focus_ring(*r);
        }
        let sig = match &focus {
            Some((id, r, c, a)) => format!(
                r#"{{"ev":"focus","id":"{id}","code":{c},"arg":{a},"x":{:.0},"y":{:.0},"w":{:.0},"h":{:.0}}}"#,
                r.x, r.y, r.w, r.h
            ),
            None => r#"{"ev":"focus","id":null}"#.to_string(),
        };
        if sig != self.focus_sig {
            dlog(self.debug, &sig);
            self.focus_sig = sig;
        }
    }

    fn hud_h(&self) -> f32 {
        (44.0 * self.ui.k + 12.0).round()
    }

    fn frame(&mut self) {
        let dt = get_frame_time().min(0.05);
        self.time += dt;
        let sw = screen_width();
        let sh = screen_height();
        let dpi = screen_dpi_scale();
        self.ui.dpi = dpi;
        self.ui.k = (sw.min(sh) / 400.0).clamp(1.0, 1.35);
        self.ui.warm_fonts();

        self.read_pointer(dpi);
        self.ui.buttons.clear();
        self.apply_a11y_actions();
        clear_background(Color::new(0.016, 0.03, 0.068, 1.0));
        if self.screen != Screen::Level {
            self.joy.hide();
        }
        match self.screen {
            Screen::Title => self.title(dt, sw, sh),
            Screen::Map => self.map(dt, sw, sh),
            Screen::Level => self.level(dt, sw, sh),
        }
        let rain = self.play.as_ref().filter(|_| self.screen == Screen::Level).map(|p| p.world.level.rain).unwrap_or(0.5);
        self.audio.update(rain);

        self.draw_focus();
        if self.ui.p.released {
            self.press_at = None;
        }
        if self.debug {
            self.log_buttons();
            self.log_joystick();
        }
        self.last_mouse = if self.touch_mode { vec2(-1.0, -1.0) } else { self.ui.p.pos };
        if !self.ready_sent {
            self.ready_sent = true;
            platform::ready();
            self.set_screen(Screen::Title);
        }
        self.sync_a11y();
    }

    /// Build this frame's UI pointer. Touches are read directly (macroquad's
    /// touch-to-mouse simulation is off): a touch that starts on the joystick
    /// belongs to it; the first other touch acts as the UI pointer, so a
    /// second finger can tap HUD buttons while the thumb is on the stick.
    fn read_pointer(&mut self, dpi: f32) {
        let mut col = InputCollector::default();
        macroquad::input::utils::repeat_all_miniquad_input(&mut col, self.input_sub);
        if !col.touches.is_empty() {
            self.touch_mode = true;
        } else if col.mouse && self.ui_touch.is_none() && !self.joy.active() {
            self.touch_mode = false;
        }

        if !self.touch_mode {
            self.ui_touch = None;
            let (mx, my) = mouse_position();
            let pressed = is_mouse_button_pressed(MouseButton::Left);
            let released = is_mouse_button_released(MouseButton::Left);
            if pressed {
                self.press_at = Some(vec2(mx, my));
            }
            self.ui.p = Pointer {
                pos: vec2(mx, my),
                down: is_mouse_button_down(MouseButton::Left),
                pressed,
                released,
                press_at: self.press_at,
                consumed: false,
            };
            return;
        }

        use miniquad::TouchPhase as Ph;
        let mut pressed = false;
        let mut released = false;
        let mut pos = if self.ui_touch.is_some() { self.touch_pos } else { vec2(-1000.0, -1000.0) };
        for (phase, id, x, y) in col.touches {
            let p = vec2(x, y) / dpi;
            match phase {
                Ph::Started => {
                    if self.joy.touch_start(id, p) {
                        continue;
                    }
                    if self.ui_touch.is_none() {
                        self.ui_touch = Some(id);
                        self.press_at = Some(p);
                        pressed = true;
                        pos = p;
                    }
                }
                Ph::Moved => {
                    if !self.joy.touch_move(id, p) && self.ui_touch == Some(id) {
                        pos = p;
                    }
                }
                Ph::Ended | Ph::Cancelled => {
                    if !self.joy.touch_end(id, p) && self.ui_touch == Some(id) {
                        self.ui_touch = None;
                        released = true;
                        pos = p;
                        if phase == Ph::Cancelled {
                            self.press_at = None;
                        }
                    }
                }
            }
        }
        self.touch_pos = pos;
        self.ui.p = Pointer {
            pos,
            down: self.ui_touch.is_some(),
            pressed,
            released,
            press_at: self.press_at,
            consumed: false,
        };
    }

    /// Debug: log the joystick layout whenever it changes.
    fn log_joystick(&mut self) {
        let j = &self.joy;
        let sig = format!(
            r#"{{"ev":"joy","side":"{}","visible":{},"touch":{},"cx":{:.1},"cy":{:.1},"r":{:.1}}}"#,
            j.side.name(),
            j.visible,
            self.touch_mode,
            j.centre.x,
            j.centre.y,
            j.radius
        );
        if sig != self.joy_sig {
            dlog(true, &sig);
            self.joy_sig = sig;
        }
    }

    // ------------------------------------------------------------- title

    fn title(&mut self, dt: f32, sw: f32, sh: f32) {
        let d = &mut self.demo;
        let input = d.pilot.input(&d.world);
        self.events.clear();
        d.world.update(dt, input, &mut self.events);
        for e in &self.events {
            if let SimEvent::Wreck(_, at) = e {
                d.fx.wreck(*at, 7);
            }
        }
        d.fx.update(dt);
        if d.world.outcome != Outcome::Playing && d.world.boats.iter().all(|b| b.done_t > 3.0) {
            *d = Demo::new();
        }
        let k = self.ui.k;
        let avail = Rect::new(0.0, 0.0, sw, sh);
        let view = View::fit(vec2(sw, sh), self.ui.dpi, avail, FOCUS);
        draw_world(&mut self.renderer, &d.world, &d.fx, &view, self.time, false, 0.75);

        // Title card.
        let daily_label = self.daily_button_label();
        let daily_best = self.daily_best.clone();
        let joy_label = self.joy_label();
        let muted = self.audio.muted;
        let u = &mut self.ui;
        let title = "PETTU LIGHTHOUSE";
        let base = u.text_size(title, 10.0).x / 10.0;
        let size = ((sw * 0.86) / base).min(56.0 * k);
        let cy = if sh < 450.0 { sh * 0.25 } else { sh * 0.29 };
        let band_top = (cy - size * 1.9).max(8.0);
        let band_h = (cy + size * 1.8 - band_top).max(size * 3.5);
        draw_rectangle(0.0, band_top, sw, band_h, Color::new(0.0, 0.02, 0.06, 0.58));
        u.pill("PREVIEW", sw / 2.0, cy - size * 1.15, (11.0 * k).max(10.0), Align::Center);
        u.text_shadow(title, sw / 2.0, cy, size, GOLD, Align::Center);
        u.text_shadow("Särkisalo archipelago · a stormy night", sw / 2.0, cy + size * 1.05, (size * 0.36).max(14.0), INK, Align::Center);
        let blink = 0.55 + 0.45 * (self.time * 3.0).sin().abs();
        let prompt = if self.jump_daily {
            "Tap to play Daily Storm"
        } else if self.debug {
            "Tap to start (debug)"
        } else {
            "Tap to start"
        };
        let prompt_y = if sh < 450.0 { sh * 0.58 } else { sh * 0.63 };
        // "Play" focus target for the hidden accessibility button.
        let pw = u.text_size(prompt, 24.0 * k).x + 24.0;
        u.buttons.push(("start".to_string(), Rect::new(sw / 2.0 - pw / 2.0, prompt_y - 18.0 * k, pw, 36.0 * k)));
        u.text_shadow(prompt, sw / 2.0, prompt_y, 24.0 * k, Color::new(1.0, 1.0, 1.0, blink), Align::Center);
        u.text_shadow(
            "Light the boats home. Don't let them drift onto the rocks.",
            sw / 2.0,
            prompt_y + 28.0 * k,
            (14.0 * k).min(sw / 34.0).max(11.0),
            INK_DIM,
            Align::Center,
        );
        let daily_h = (44.0 * k).round();
        let daily_w = (sw - 32.0).min(340.0 * k);
        let daily_y = (prompt_y + 52.0 * k).min(sh - daily_h - 32.0);
        let mut daily_r = Rect::new((sw - daily_w) / 2.0, daily_y, daily_w, daily_h);
        // Joystick side toggle: under the Daily button, beside it on short
        // screens, or in the top-left corner as a last resort.
        let joy_w = (u.text_size(&joy_label, (daily_h * 0.42).min(22.0 * k)).x + 36.0).max(170.0);
        let gap = 10.0 * k;
        let joy_r = if daily_r.bottom() + gap + daily_h <= sh - 30.0 {
            Rect::new((sw - joy_w) / 2.0, daily_r.bottom() + gap, joy_w, daily_h)
        } else if daily_w + gap + joy_w <= sw - 32.0 {
            let x0 = (sw - daily_w - gap - joy_w) / 2.0;
            daily_r.x = x0;
            Rect::new(x0 + daily_w + gap, daily_y, joy_w, daily_h)
        } else {
            Rect::new(6.0, 6.0, joy_w, 44.0 * k)
        };
        let daily_clicked = Self::daily_button(u, daily_r, &daily_label, daily_best.as_ref());
        let joy_clicked = u.button("joyside", joy_r, &joy_label);
        let b = 44.0 * k;
        let mute_r = Rect::new(sw - b - 6.0, 6.0, b, b);
        let mute_clicked = u.button_frame("mute", mute_r);
        ui::icon_speaker(mute_r, INK, muted);

        let badge = format!("v{VERSION} · {GIT_SHA}");
        u.text(&badge, 10.0, sh - 14.0, 13.0, Color::new(0.75, 0.8, 0.9, 0.8), Align::Left);
        u.text("Newborg Game Labs", sw - 10.0, sh - 14.0, 13.0, Color::new(0.75, 0.8, 0.9, 0.8), Align::Right);

        let pressed_btn = self.press_at.is_some_and(|p| daily_r.contains(p) || joy_r.contains(p) || mute_r.contains(p));
        let go = (self.ui.p.released && self.press_at.is_some() && !pressed_btn && !self.ui.p.consumed)
            || is_key_pressed(KeyCode::Enter)
            || is_key_pressed(KeyCode::Space)
            || is_key_pressed(KeyCode::KpEnter);
        if joy_clicked {
            self.audio.start();
            self.toggle_joy_side();
        } else if mute_clicked {
            self.audio.start();
            self.toggle_mute();
        } else if daily_clicked {
            self.audio.start();
            self.jump_daily = false;
            self.start_daily();
        } else if go {
            self.audio.start();
            if self.jump_daily {
                self.jump_daily = false;
                self.start_daily();
            } else if let Some(n) = self.jump.take() {
                self.start_level(n);
            } else {
                self.audio.play(Sfx::Click);
                self.map_sel = self.progress.unlocked();
                self.set_screen(Screen::Map);
            }
        }
        if is_key_pressed(KeyCode::M) {
            self.toggle_mute();
        }
    }

    // --------------------------------------------------------------- map

    fn map(&mut self, _dt: f32, sw: f32, sh: f32) {
        let k = self.ui.k;
        let hud = self.hud_h();
        let foot = (56.0 * k).round();
        let inline_daily = sw >= 680.0;
        let daily_bar = if inline_daily { 0.0 } else { (44.0 * k + 10.0).round() };
        let avail = Rect::new(8.0, hud + daily_bar, sw - 16.0, sh - hud - daily_bar - foot);
        let focus = Rect::new(4.0, 6.0, 172.0, 164.0);
        let view = View::fit(vec2(sw, sh), self.ui.dpi, avail, focus);
        let unlocked = self.progress.unlocked();
        let stars = self.progress.stars;
        let t = self.time;
        let sel = self.map_sel;
        let daily_label = self.daily_button_label();
        let daily_best = self.daily_best.clone();
        let light = LightParams {
            beam_angle: 0.0,
            half_width: 0.0,
            range: 1.0,
            glow: 1.0,
            flash: 1.0,
            fog: 0.0,
            time: t,
            wind: vec2(0.6, 0.2),
            dim: 0.62,
            calm: 1.0,
        };
        self.renderer.frame(&view, &light, || draw_map(unlocked, sel, t), || {});

        // Node labels & hit testing.
        let mut clicked = None;
        let u = &mut self.ui;
        for (i, &n) in MAP_NODES.iter().enumerate() {
            let s = view.to_screen(n);
            let num = i + 1;
            let locked = num > unlocked;
            let r = 26.0 * k;
            let hit = Rect::new(s.x - r, s.y - r, r * 2.0, r * 2.0);
            if !locked {
                u.buttons.push((format!("node{num}"), hit));
            }
            if !locked && u.p.released && u.p.press_at.is_some_and(|p| hit.contains(p)) && hit.contains(u.p.pos) {
                clicked = Some(num);
            }
            let col = if locked { Color::new(0.5, 0.55, 0.62, 1.0) } else { INK };
            u.text_shadow(&num.to_string(), s.x, s.y - view.zoom * 16.0, 20.0 * k, col, Align::Center);
            if stars[i] > 0 {
                ui::stars_row(s.x, s.y + view.zoom * 15.0, 6.5 * k, stars[i]);
            } else if num == unlocked {
                let a = 0.6 + 0.4 * (t * 4.0).sin();
                u.text_shadow("NEW", s.x, s.y + view.zoom * 15.0, 13.0 * k, Color::new(1.0, 0.85, 0.4, a), Align::Center);
            }
        }

        // Top bar + Daily Storm entry.
        let b = 44.0 * k;
        let mute_r = Rect::new(sw - b - 6.0, 6.0, b, b);
        let preview_r = u.pill("PREVIEW", mute_r.x - 10.0, hud / 2.0, (11.0 * k).max(10.0), Align::Right);
        let map_title = "Pettu Archipelago";
        let (title_max, daily_r) = if inline_daily {
            let max_daily_w = (preview_r.x - 240.0 * k).clamp(210.0, 340.0 * k);
            let dr = Rect::new(preview_r.x - max_daily_w - 12.0, 6.0, max_daily_w, b);
            ((dr.x - 24.0).max(80.0), dr)
        } else {
            let dw = (sw - 20.0).min(360.0 * k);
            let dr = Rect::new((sw - dw) / 2.0, hud + 4.0, dw, b);
            ((preview_r.x - 24.0).max(80.0), dr)
        };
        let map_ts = (20.0 * k).min(title_max / (u.text_size(map_title, 10.0).x / 10.0).max(1.0));
        u.text_shadow(map_title, 14.0, hud / 2.0, map_ts, GOLD, Align::Left);
        let daily_clicked = Self::daily_button(u, daily_r, &daily_label, daily_best.as_ref());
        let mute = u.button_frame("mute", mute_r);
        ui::icon_speaker(mute_r, INK, self.audio.muted);

        // Footer: selected level + play.
        let l = level(sel);
        let fy = sh - foot;
        draw_rectangle(0.0, fy, sw, foot, Color::new(0.02, 0.04, 0.09, 0.85));
        let play_w = 96.0 * k;
        let play_r = Rect::new(sw - play_w - 8.0, fy + 6.0, play_w, foot - 12.0);
        let play = u.button_primary("Play", play_r, "Play");
        let label = format!("{} · {}", sel, l.name);
        let maxw = sw - play_w - 28.0;
        let size = (16.0 * k).min(maxw / (u.text_size(&label, 10.0).x / 10.0));
        u.text(&label, 12.0, fy + foot * 0.36, size, INK, Align::Left);
        let size2 = (12.0 * k).min(maxw / (u.text_size(l.intro, 10.0).x / 10.0).max(1.0)).max(10.0);
        u.text(l.intro, 12.0, fy + foot * 0.70, size2, INK_DIM, Align::Left);

        if mute || is_key_pressed(KeyCode::M) {
            self.toggle_mute();
        }
        if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D) {
            self.map_sel = (self.map_sel + 1).min(unlocked);
        }
        if is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A) {
            self.map_sel = (self.map_sel.max(2)) - 1;
        }
        if daily_clicked {
            self.start_daily();
        } else if let Some(n) = clicked {
            if n == self.map_sel {
                self.start_level(n);
            } else {
                self.map_sel = n;
                self.audio.play(Sfx::Click);
            }
        } else if play || is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
            self.start_level(self.map_sel);
        }
    }

    // ------------------------------------------------------------- level

    fn level(&mut self, dt: f32, sw: f32, sh: f32) {
        let Some(mut p) = self.play.take() else {
            self.set_screen(Screen::Map);
            return;
        };
        let k = self.ui.k;
        // Short landscape screens get a HUD column instead of a top bar.
        let side = sw > sh * 1.45 && sh < 640.0;
        // First play: room for readable "saved" / "wrecks" labels.
        let hud = self.hud_h() + if p.first_play { if side { 22.0 } else { 18.0 } } else { 0.0 };
        let field = if side { Rect::new(hud, 0.0, sw - hud, sh) } else { Rect::new(0.0, hud, sw, sh - hud) };
        let avail = Rect::new(field.x + 2.0, field.y + 2.0, field.w - 4.0, field.h - 4.0);
        let view = View::fit(vec2(sw, sh), self.ui.dpi, avail, FOCUS);
        let fcx = field.center().x;
        let playing = p.world.outcome == Outcome::Playing;

        // ---- input → beam
        // Touch aims only through the joystick; mouse aims as before.
        let mpos = self.ui.p.pos;
        let in_field = field.contains(mpos);
        let mouse_moved = (mpos - self.last_mouse).length() > 0.5;
        let dragging = self.ui.p.down && self.press_at.is_some_and(|s| field.contains(s));
        if !self.touch_mode && !p.paused && in_field && (dragging || (mouse_moved && self.last_mouse.x >= 0.0)) {
            self.pointer_aim = true;
        }
        let mut input = BeamInput::None;
        let left = is_key_down(KeyCode::A) || is_key_down(KeyCode::Left);
        let right = is_key_down(KeyCode::D) || is_key_down(KeyCode::Right);
        if left || right {
            self.pointer_aim = false;
            self.joy.reset_aim();
            let dir = right as i32 - left as i32;
            if dir != 0 {
                input = BeamInput::Turn(dir as f32);
            }
        } else if self.touch_mode {
            if let Some(a) = self.joy.target {
                input = BeamInput::Target(a);
            }
        } else if self.pointer_aim {
            let w = view.to_world(mpos);
            let d = w - LIGHTHOUSE;
            if d.length() > 1.0 {
                input = BeamInput::Target(d.y.atan2(d.x));
            }
        }
        if p.paused {
            input = BeamInput::None;
        }

        // ---- simulate
        if !p.paused {
            let before = p.world.beam.angle;
            self.events.clear();
            p.world.update(dt, input, &mut self.events);
            p.beam_travel += sim::wrap_angle(p.world.beam.angle - before).abs();
            p.intro_t += dt;
            p.hint_t += dt;
            p.fx.update(dt);
            p.shake = (p.shake - dt * 2.5).max(0.0);
            for pop in &mut p.pops {
                pop.t += dt;
            }
            p.pops.retain(|q| q.t < 1.6);
            for e in self.events.clone() {
                match e {
                    SimEvent::Spawn(id) => {
                        self.audio.play(Sfx::Horn);
                        dlog(self.debug, &format!(r#"{{"ev":"spawn","id":{id}}}"#));
                    }
                    SimEvent::Saved(id) => {
                        self.audio.play(Sfx::Chime);
                        p.fx.saved(levels::HARBOR);
                        p.pops.push(Pop { at: levels::HARBOR, t: 0.0, text: "+1 safe", color: GOLD });
                        dlog(self.debug, &format!(r#"{{"ev":"saved","id":{id},"saved":{}}}"#, p.world.saved));
                    }
                    SimEvent::Wreck(id, at) => {
                        self.audio.play(Sfx::Crash);
                        p.fx.wreck(at, id as u32 + 1);
                        p.shake = 1.0;
                        p.pops.push(Pop { at, t: 0.0, text: "Wrecked!", color: RED });
                        dlog(self.debug, &format!(r#"{{"ev":"wreck","id":{id},"wrecks":{}}}"#, p.world.wrecks));
                    }
                    SimEvent::Lost(id) => {
                        self.audio.play(Sfx::Horn);
                        let at = p.world.boats.iter().find(|b| b.id == id).map(|b| b.pos).unwrap_or(LIGHTHOUSE);
                        p.pops.push(Pop { at: at.clamp(vec2(10.0, 10.0), vec2(170.0, 170.0)), t: 0.0, text: "Lost at sea", color: RED });
                        dlog(self.debug, &format!(r#"{{"ev":"wreck","id":{id},"lost":true,"wrecks":{}}}"#, p.world.wrecks));
                    }
                    SimEvent::Flash => self.audio.play(Sfx::Thunder),
                }
            }
            if !playing || p.world.outcome != Outcome::Playing {
                p.end_t += dt;
            }
        }

        // ---- outcome bookkeeping
        if p.world.outcome != Outcome::Playing && !p.result_logged {
            p.result_logged = true;
            let won = p.world.outcome == Outcome::Won;
            let stars = if won { p.world.stars() } else { 0 };
            match &p.mode {
                PlayMode::Campaign(n) => {
                    if won {
                        if campaign_is_new_best(won, p.world.saved, stars, self.progress.stars[n - 1]) {
                            p.new_best = true;
                            self.progress.stars[n - 1] = stars;
                            self.progress.save();
                        }
                        self.audio.play(Sfx::Win);
                        self.a11y_announce = Some(format!(
                            "Harbor safe! Saved {}, wrecks {}, {} stars.",
                            p.world.saved, p.world.wrecks, stars
                        ));
                        dlog(self.debug, &format!(r#"{{"ev":"win","level":{n},"stars":{stars},"saved":{},"wrecks":{}}}"#, p.world.saved, p.world.wrecks));
                    } else {
                        self.audio.play(Sfx::Lose);
                        self.a11y_announce = Some(format!(
                            "Lost to the rocks. Wrecks {} of {} allowed.",
                            p.world.wrecks, p.world.level.allowed_wrecks
                        ));
                        dlog(self.debug, &format!(r#"{{"ev":"lose","level":{n},"saved":{},"wrecks":{}}}"#, p.world.saved, p.world.wrecks));
                    }
                }
                PlayMode::Daily { date, seed, hash } => {
                    let cand = DailyBest {
                        date: date.clone(),
                        saved: p.world.saved,
                        total: p.world.total_boats(),
                        stars,
                        secs: p.world.time.round() as u32,
                    };
                    if cand.qualifies_as_new_best(self.daily_best.as_ref()) {
                        p.new_best = true;
                        cand.save();
                        self.daily_best = Some(cand);
                    }
                    self.audio.play(if won { Sfx::Win } else { Sfx::Lose });
                    self.a11y_announce = Some(if won {
                        format!("Daily Storm safe! {} of {} saved, {} stars.", p.world.saved, p.world.total_boats(), stars)
                    } else {
                        format!("Lost in the storm. {} of {} saved.", p.world.saved, p.world.total_boats())
                    });
                    let ev_name = if won { "win" } else { "lose" };
                    dlog(
                        self.debug,
                        &format!(
                            r#"{{"ev":"{ev_name}","daily":true,"date":"{date}","seed":{seed},"hash":"{hash:08x}","stars":{stars},"saved":{},"total":{},"wrecks":{},"secs":{:.1}}}"#,
                            p.world.saved,
                            p.world.total_boats(),
                            p.world.wrecks,
                            p.world.time
                        ),
                    );
                }
            }
        }

        // ---- debug telemetry (CSS pixel coordinates)
        if self.debug {
            p.log_t += dt;
            if p.log_t >= 0.25 {
                p.log_t = 0.0;
                let lh = view.to_screen(LIGHTHOUSE);
                let list: Vec<String> = p
                    .world
                    .boats
                    .iter()
                    .filter(|b| b.state == BoatState::Sailing)
                    .map(|b| {
                        let s = view.to_screen(b.pos);
                        format!(
                            r#"{{"id":{},"x":{:.1},"y":{:.1},"conf":{:.2},"lit":{}}}"#,
                            b.id,
                            s.x,
                            s.y,
                            b.confidence(),
                            b.lit
                        )
                    })
                    .collect();
                dlog(
                    true,
                    &format!(
                        r#"{{"ev":"boats","t":{:.2},"beam":{:.3},"joy":{},"lh":[{:.1},{:.1}],"saved":{},"wrecks":{},"paused":{},"list":[{}]}}"#,
                        p.world.time,
                        p.world.beam.angle,
                        self.joy.json(),
                        lh.x,
                        lh.y,
                        p.world.saved,
                        p.world.wrecks,
                        p.paused,
                        list.join(",")
                    ),
                );
            }
        }

        // ---- draw world
        let mut v = view;
        if p.shake > 0.0 {
            let s = p.shake * p.shake * 3.0 * v.zoom.min(3.0);
            v.offset += vec2((self.time * 71.0).sin() * s, (self.time * 53.0).cos() * s);
        }
        draw_world(&mut self.renderer, &p.world, &p.fx, &v, self.time, true, 1.0);
        let first_play = p.first_play;
        let u = &mut self.ui;
        for pop in &p.pops {
            let s = v.to_screen(pop.at) - vec2(0.0, 14.0 * k + pop.t * 26.0);
            let a = (1.6 - pop.t).min(1.0);
            u.text_shadow(pop.text, s.x, s.y, 15.0 * k, Color::new(pop.color.r, pop.color.g, pop.color.b, a), Align::Center);
        }

        // ---- intro banner and tutorial hint
        if p.intro_t < 3.2 && playing {
            let a = (3.2 - p.intro_t).min(1.0) * (p.intro_t * 3.0).min(1.0);
            let l = &p.world.level;
            let cy = field.y + field.h * 0.22;
            let title = match &p.mode {
                PlayMode::Campaign(_) => format!("Level {} · {}", l.number, l.name),
                PlayMode::Daily { date, .. } => format!("Daily Storm · {date}"),
            };
            let ts = (24.0 * k).min(field.w * 0.9 / (u.text_size(&title, 10.0).x / 10.0));
            draw_rectangle(field.x, cy - ts * 1.1, field.w, ts * 2.9, Color::new(0.0, 0.02, 0.06, 0.6 * a));
            u.text_shadow(&title, fcx, cy, ts, Color::new(1.0, 0.82, 0.38, a), Align::Center);
            let is = (15.0 * k).min(field.w * 0.9 / (u.text_size(l.intro, 10.0).x / 10.0));
            u.text_shadow(l.intro, fcx, cy + ts * 1.15, is, Color::new(0.95, 0.93, 0.86, a), Align::Center);
        }
        // Joystick: bottom corner of the play field, only for touch and only while playing.
        self.joy.layout(field, k);
        if self.touch_mode && playing && !p.paused {
            self.joy.visible = true;
        } else {
            self.joy.hide();
        }
        if matches!(p.mode, PlayMode::Campaign(1)) && playing && !p.paused && (p.beam_travel < 2.5 || p.hint_t < 7.0) && p.intro_t > 0.6 {
            let a = 0.65 + 0.35 * (self.time * 3.0).sin();
            let msg = if self.touch_mode { "Use the joystick to aim the light" } else { "Drag to aim the light" };
            let sub = "Boats only follow the channel while lit";
            // Horizontal span and baseline that keep clear of the joystick.
            let mut lo = field.x + 8.0;
            let mut hi = field.right() - 8.0;
            let mut y = sh - 40.0 * k;
            let ms = (18.0 * k).min((field.w - 32.0) / (u.text_size(msg, 10.0).x / 10.0));
            let box_w = u.text_size(msg, ms).x + 28.0;
            if self.joy.visible {
                let jr = self.joy.rect();
                let (slo, shi) = match self.joy.side {
                    Side::Right => (lo, jr.x - 10.0),
                    Side::Left => (jr.right() + 10.0, hi),
                };
                if shi - slo >= box_w {
                    lo = slo;
                    hi = shi;
                } else {
                    y = jr.y - 12.0 - 18.0 * k;
                }
            }
            let cx = (lo + hi) / 2.0;
            let hw = (box_w / 2.0).min((hi - lo) / 2.0);
            draw_rectangle(cx - hw, y - 18.0 * k, hw * 2.0, 36.0 * k, Color::new(0.0, 0.02, 0.06, 0.6));
            u.text_shadow(msg, cx, y, ms, Color::new(1.0, 0.9, 0.6, a), Align::Center);
            let s2 = (13.0 * k).min((hi - lo) * 0.95 / (u.text_size(sub, 10.0).x / 10.0));
            if p.hint_t > 3.0 {
                u.text_shadow(sub, cx, y - 30.0 * k, s2, INK, Align::Center);
            }
        }

        // ---- HUD
        let b = 44.0 * k;
        let bar = Color::new(0.01, 0.025, 0.06, 0.78);
        let edge = Color::new(0.95, 0.78, 0.40, 0.35);
        let bx0 = if side { ((hud - b) / 2.0).round() } else { 6.0 };
        let pause_r = Rect::new(bx0, 6.0, b, b);
        let mute_r = if side { Rect::new(bx0, sh - b - 6.0, b, b) } else { Rect::new(sw - b - 6.0, 6.0, b, b) };
        if side {
            draw_rectangle(0.0, 0.0, hud, sh, bar);
            draw_rectangle(hud - 1.0, 0.0, 1.0, sh, edge);
        } else {
            draw_rectangle(0.0, 0.0, sw, hud, bar);
            draw_rectangle(0.0, hud - 1.0, sw, 1.0, edge);
        }
        let pause_clicked = u.button_frame("pause", pause_r);
        ui::icon_pause(pause_r, INK);
        let mute_clicked = u.button_frame("mute", mute_r);
        ui::icon_speaker(mute_r, INK, self.audio.muted);

        let needed = p.world.needed();
        let saved_col = if p.world.saved >= needed { GOLD } else { INK };
        let saved_txt = format!("{}/{}", p.world.saved.min(99), p.world.total_boats());
        let wcol = if p.world.wrecks >= p.world.level.allowed_wrecks && p.world.wrecks > 0 { RED } else { INK };
        let wreck_txt = format!("{}/{}", p.world.wrecks, p.world.level.allowed_wrecks);
        let wind = p.world.level.wind;
        let strength = (wind.length() / 3.0).min(1.0);
        let wl = if strength <= 0.01 { "calm" } else if strength < 0.5 { "wind" } else { "gale" };
        let wind_col = Color::new(0.65, 0.85, 1.0, 1.0);
        if side {
            // Three stacked cells between the buttons: icon above, value below (and short label on first play).
            let top = pause_r.bottom() + 6.0;
            let cell = (mute_r.y - 6.0 - top) / 3.0;
            let cx = hud / 2.0;
            let ts = (16.0 * k).min(hud * 0.30).min(cell * 0.28);
            let lbl_max_w = (hud - 8.0).max(20.0);
            let lbl_sz = |s: &str| -> f32 {
                let aspect = (u.text_size(s, 10.0).x / 10.0).max(0.5);
                HUD_LABEL.min(lbl_max_w / aspect).min(cell * 0.24)
            };
            let c0 = top + cell * 0.5;
            if first_play {
                ui::icon_boat(cx, c0 - ts * 1.0, ts * 1.25, saved_col);
                u.text(&saved_txt, cx, c0 + ts * 0.15, ts * 0.92, saved_col, Align::Center);
                u.text("saved", cx, c0 + ts * 1.35, lbl_sz("saved"), INK_DIM, Align::Center);
            } else {
                ui::icon_boat(cx, c0 - ts * 0.7, ts * 1.3, saved_col);
                u.text(&saved_txt, cx, c0 + ts * 0.6, ts, saved_col, Align::Center);
            }
            let c1 = top + cell * 1.5;
            if first_play {
                ui::icon_wreck(cx, c1 - ts * 1.0, ts * 0.95, RED);
                u.text(&wreck_txt, cx, c1 + ts * 0.15, ts * 0.92, wcol, Align::Center);
                u.text("wrecks", cx, c1 + ts * 1.35, lbl_sz("wrecks"), INK_DIM, Align::Center);
            } else {
                ui::icon_wreck(cx, c1 - ts * 0.7, ts, RED);
                u.text(&wreck_txt, cx, c1 + ts * 0.6, ts, wcol, Align::Center);
            }
            let c2 = top + cell * 2.5;
            ui::icon_wind(cx, c2 - ts * 0.7, ts * 1.4, wind, strength, wind_col);
            u.text(wl, cx, c2 + ts * 0.6, ts * 0.8, INK_DIM, Align::Center);
        } else {
            let mid_l = pause_r.right() + 6.0;
            let mid_r = mute_r.x - 6.0;
            let slot = ((mid_r - mid_l) / 3.0).min(130.0 * k);
            let start = (mid_l + mid_r) / 2.0 - slot * 1.5;
            let ts = (18.0 * k).min(slot * 0.30);
            let cy = hud / 2.0;
            let x0 = start + slot * 0.5;
            let x1 = start + slot * 1.5;
            let x2 = start + slot * 2.5;
            if first_play {
                let top_y = 6.0 + b * 0.42;
                let bot_y = hud - 6.0 - HUD_LABEL * 0.55;
                let num_s = (ts * 0.95).min(hud * 0.30);
                let lbl_max_w = (slot - 8.0).max(24.0);
                let lbl_sz = |s: &str| -> f32 {
                    let aspect = (u.text_size(s, 10.0).x / 10.0).max(0.5);
                    HUD_LABEL.min(lbl_max_w / aspect)
                };
                ui::icon_boat(x0 - slot * 0.24, top_y, num_s * 1.15, saved_col);
                u.text(&saved_txt, x0 - slot * 0.04, top_y, num_s, saved_col, Align::Left);
                u.text("saved", x0, bot_y, lbl_sz("saved"), INK_DIM, Align::Center);

                ui::icon_wreck(x1 - slot * 0.22, top_y, num_s * 0.95, RED);
                u.text(&wreck_txt, x1 - slot * 0.04, top_y, num_s, wcol, Align::Left);
                u.text("wrecks", x1, bot_y, lbl_sz("wrecks"), INK_DIM, Align::Center);

                ui::icon_wind(x2 - slot * 0.20, cy, ts * 1.35, wind, strength, wind_col);
                u.text(wl, x2, cy, ts * 0.8, INK_DIM, Align::Left);
            } else {
                ui::icon_boat(x0 - slot * 0.26, cy, ts * 1.15, saved_col);
                u.text(&saved_txt, x0 - slot * 0.04, cy, ts, saved_col, Align::Left);
                ui::icon_wreck(x1 - slot * 0.24, cy, ts, RED);
                u.text(&wreck_txt, x1 - slot * 0.04, cy, ts, wcol, Align::Left);
                ui::icon_wind(x2 - slot * 0.20, cy, ts * 1.35, wind, strength, wind_col);
                u.text(wl, x2, cy, ts * 0.8, INK_DIM, Align::Left);
            }
        }

        if self.joy.visible {
            self.joy.draw(p.world.beam.angle);
            u.buttons.push(("joystick".to_string(), self.joy.rect()));
        }

        // ---- pause / result overlays
        let mut action: Option<&str> = None;
        if (pause_clicked || is_key_pressed(KeyCode::P) || is_key_pressed(KeyCode::Escape))
            && p.world.outcome == Outcome::Playing {
                p.paused = !p.paused;
                self.audio.play(Sfx::Click);
                self.a11y_announce = Some(if p.paused { "Game paused." } else { "Game resumed." }.to_string());
                dlog(self.debug, &format!(r#"{{"ev":"pause","paused":{}}}"#, p.paused));
            }
        if mute_clicked || is_key_pressed(KeyCode::M) {
            action = Some("mute");
        }
        if is_key_pressed(KeyCode::R) {
            action = Some("retry");
        }

        let show_result = p.world.outcome != Outcome::Playing && p.end_t > 1.4;
        if p.paused {
            draw_rectangle(field.x, field.y, field.w, field.h, Color::new(0.0, 0.0, 0.0, 0.45));
            let pw = (field.w - 32.0).min(300.0 * k);
            let bh = 50.0 * k;
            let gap = 10.0 * k;
            let (bh, gap) = if 60.0 * k + 5.0 * (bh + gap) + gap > field.h - 12.0 { (44.0, 6.0) } else { (bh, gap) };
            let ph = 60.0 * k + 5.0 * (bh + gap) + gap;
            let r = Rect::new(fcx - pw / 2.0, field.y + (field.h - ph) / 2.0, pw, ph);
            u.panel(r);
            u.text_shadow("Paused", r.x + pw / 2.0, r.y + 32.0 * k, 24.0 * k, GOLD, Align::Center);
            let bx = r.x + 16.0 * k;
            let bw = pw - 32.0 * k;
            let mut y = r.y + 60.0 * k;
            if u.button("Resume", Rect::new(bx, y, bw, bh), "Resume") {
                action = Some("resume");
            }
            y += bh + gap;
            if u.button("Retry", Rect::new(bx, y, bw, bh), "Retry") {
                action = Some("retry");
            }
            y += bh + gap;
            if u.button("Map", Rect::new(bx, y, bw, bh), "Map") {
                action = Some("map");
            }
            y += bh + gap;
            let snd = if self.audio.muted { "Sound: off" } else { "Sound: on" };
            if u.button("sound", Rect::new(bx, y, bw, bh), snd) {
                action = Some("mute");
            }
            y += bh + gap;
            let joy = format!("Joystick: {}", self.joy.side.name());
            if u.button("joyside", Rect::new(bx, y, bw, bh), &joy) {
                action = Some("joyside");
            }
            if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
                action = Some("resume");
            }
        } else if show_result {
            let won = p.world.outcome == Outcome::Won;
            let a = ((p.end_t - 1.4) * 4.0).min(1.0);
            draw_rectangle(field.x, field.y, field.w, field.h, Color::new(0.0, 0.0, 0.0, 0.45 * a));
            let pw = (field.w - 24.0).min(380.0 * k);
            let bh = (50.0 * k).min((field.h * 0.16).max(44.0));
            match &p.mode {
                PlayMode::Daily { date, .. } => {
                    let ph = (252.0 * k).min(field.h - 14.0);
                    let r = Rect::new(fcx - pw / 2.0, field.y + (field.h - ph) / 2.0, pw, ph);
                    u.panel(r);
                    let cx = r.x + pw / 2.0;
                    let head = if won { "Daily Storm safe!" } else { "Lost in the storm" };
                    let hcol = if won { GOLD } else { RED };
                    u.text_shadow(head, cx, r.y + ph * 0.12, (24.0 * k).min(pw * 0.075), hcol, Align::Center);
                    let sub = format!("Daily Storm · {date} · {}", daily::format_time(p.world.time));
                    let s0 = (13.0 * k).min((pw - 24.0) / (u.text_size(&sub, 10.0).x / 10.0).max(1.0));
                    u.text(&sub, cx, r.y + ph * 0.24, s0, INK_DIM, Align::Center);
                    let stars = if won { p.world.stars() } else { 0 };
                    ui::stars_row(cx, r.y + ph * 0.37, (14.0 * k).min(ph * 0.06), stars);

                    // Per-boat outcome row in spawn order.
                    let results = daily::boat_results(&p.world);
                    let count = results.len().max(1) as f32;
                    let step = ((pw - 36.0) / count).min(28.0 * k);
                    let row_x = cx - step * (count - 1.0) * 0.5;
                    let row_y = r.y + ph * 0.53;
                    let icon_s = (step * 0.72).min(18.0 * k);
                    for (i, &ok) in results.iter().enumerate() {
                        let ix = row_x + i as f32 * step;
                        if ok {
                            ui::icon_boat(ix, row_y, icon_s, GOLD);
                        } else {
                            ui::icon_wreck(ix, row_y, icon_s * 0.75, RED);
                        }
                    }

                    let line = daily::result_summary(
                        p.world.saved,
                        p.world.total_boats(),
                        p.new_best,
                        self.daily_best.as_ref(),
                    );
                    let s1 = (15.0 * k).min((pw - 24.0) / (u.text_size(&line, 10.0).x / 10.0).max(1.0));
                    u.text(&line, cx, r.y + ph * 0.66, s1, INK, Align::Center);

                    let gap = 8.0 * k;
                    let bw = (pw - 32.0 * k - gap * 2.0) / 3.0;
                    let by = r.bottom() - bh - 14.0 * k;
                    let mut bx = r.x + 16.0 * k;
                    if u.button_primary("Share", Rect::new(bx, by, bw, bh), "Share") {
                        action = Some("share");
                    }
                    bx += bw + gap;
                    if u.button("Retry", Rect::new(bx, by, bw, bh), "Retry") {
                        action = Some("retry");
                    }
                    bx += bw + gap;
                    if u.button("Map", Rect::new(bx, by, bw, bh), "Map") {
                        action = Some("map");
                    }
                    if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
                        action = Some(if won { "share" } else { "retry" });
                    }
                }
                PlayMode::Campaign(level_no) => {
                    let level_no = *level_no;
                    let ph = (if won { 220.0 } else { 190.0 }) * k;
                    let r = Rect::new(fcx - pw / 2.0, field.y + (field.h - ph) / 2.0, pw, ph);
                    u.panel(r);
                    let cx = r.x + pw / 2.0;
                    if won {
                        u.text_shadow("Harbor safe!", cx, r.y + 30.0 * k, 26.0 * k, GOLD, Align::Center);
                        ui::stars_row(cx, r.y + 74.0 * k, 16.0 * k, p.world.stars());
                        let line = format!(
                            "Saved {} · wrecks {}{}",
                            p.world.saved,
                            p.world.wrecks,
                            if p.new_best && p.world.saved > 0 { " · new best" } else { "" }
                        );
                        let s = (15.0 * k).min((pw - 20.0) / (u.text_size(&line, 10.0).x / 10.0));
                        u.text(&line, cx, r.y + 112.0 * k, s, INK, Align::Center);
                        if level_no == LEVEL_COUNT {
                            u.text("Every harbor on Pettu is safe tonight.", cx, r.y + 136.0 * k, (12.0 * k).min((pw - 20.0) / 30.0), INK_DIM, Align::Center);
                        }
                    } else {
                        u.text_shadow("Lost to the rocks", cx, r.y + 30.0 * k, 24.0 * k, RED, Align::Center);
                        let line = format!("Wrecks {} of {} allowed", p.world.wrecks, p.world.level.allowed_wrecks);
                        u.text(&line, cx, r.y + 66.0 * k, 15.0 * k, INK, Align::Center);
                        let tip = "Tip: sweep back before a boat's ring runs out";
                        let s = (13.0 * k).min((pw - 20.0) / (u.text_size(tip, 10.0).x / 10.0));
                        u.text(tip, cx, r.y + 92.0 * k, s, INK_DIM, Align::Center);
                    }
                    let has_next = won && level_no < LEVEL_COUNT;
                    let n = if has_next { 3.0 } else { 2.0 };
                    let gap = 10.0 * k;
                    let bw = (pw - 32.0 * k - gap * (n - 1.0)) / n;
                    let by = r.bottom() - bh - 16.0 * k;
                    let mut bx = r.x + 16.0 * k;
                    if u.button("Retry", Rect::new(bx, by, bw, bh), "Retry") {
                        action = Some("retry");
                    }
                    bx += bw + gap;
                    if u.button("Map", Rect::new(bx, by, bw, bh), "Map") {
                        action = Some("map");
                    }
                    bx += bw + gap;
                    if has_next && u.button_primary("Next", Rect::new(bx, by, bw, bh), "Next") {
                        action = Some("next");
                    }
                    if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
                        action = Some(if has_next { "next" } else if won { "map" } else { "retry" });
                    }
                }
            }
        }

        let mode = p.mode.clone();
        if action == Some("share") {
            self.trigger_daily_share(&p);
        }
        self.play = Some(p);
        match action {
            Some("resume") => {
                if let Some(p) = self.play.as_mut() {
                    p.paused = false;
                }
                self.audio.play(Sfx::Click);
                self.a11y_announce = Some("Game resumed.".to_string());
                dlog(self.debug, r#"{"ev":"pause","paused":false}"#);
            }
            Some("retry") => match mode {
                PlayMode::Campaign(n) => self.start_level(n),
                PlayMode::Daily { .. } => self.start_daily(),
            },
            Some("next") => {
                if let PlayMode::Campaign(n) = mode {
                    self.start_level((n + 1).min(LEVEL_COUNT));
                }
            }
            Some("map") => {
                self.audio.play(Sfx::Click);
                self.map_sel = self.progress.unlocked();
                self.set_screen(Screen::Map);
            }
            Some("mute") => self.toggle_mute(),
            Some("joyside") => self.toggle_joy_side(),
            _ => {}
        }
    }
}

fn draw_world(r: &mut Renderer, world: &World, fx: &Effects, view: &View, time: f32, rings: bool, dim: f32) {
    let lvl = &world.level;
    let light = LightParams {
        beam_angle: world.beam.angle,
        half_width: world.beam.half_width,
        range: world.beam.range,
        glow: world.glow_radius(),
        flash: (world.flash / sim::FLASH_TIME).clamp(0.0, 1.0),
        fog: lvl.fog,
        time,
        wind: lvl.wind,
        dim,
        calm: 0.0,
    };
    r.frame(
        view,
        &light,
        || render::draw_world_lit(world, fx, view, time, rings),
        || render::draw_world_dark(world, fx, view, time, rings),
    );
}

const MAP_NODES: [Vec2; LEVEL_COUNT] = [
    Vec2::new(42.0, 138.0),
    Vec2::new(74.0, 104.0),
    Vec2::new(122.0, 118.0),
    Vec2::new(138.0, 66.0),
    Vec2::new(92.0, 40.0),
];

fn draw_map(unlocked: usize, sel: usize, t: f32) {
    use render::{px, C_FOAM, C_GRANITE, C_GRASS, C_PINE};
    // Mainland coast along the top-left and scattered skerries.
    let blobs: [(f32, f32, f32); 26] = [
        (-30.0, -40.0, 30.0),
        (20.0, -60.0, 26.0),
        (120.0, -50.0, 18.0),
        (190.0, -20.0, 14.0),
        (210.0, 70.0, 12.0),
        (-40.0, 120.0, 20.0),
        (-20.0, 220.0, 24.0),
        (60.0, 240.0, 18.0),
        (150.0, 230.0, 22.0),
        (220.0, 200.0, 16.0),
        (110.0, 200.0, 4.0),
        (40.0, 205.0, 5.0),
        (-6.0, 10.0, 26.0),
        (18.0, -4.0, 20.0),
        (40.0, -10.0, 16.0),
        (-10.0, 50.0, 18.0),
        (160.0, 160.0, 10.0),
        (176.0, 140.0, 9.0),
        (20.0, 92.0, 4.0),
        (100.0, 150.0, 5.0),
        (150.0, 100.0, 3.0),
        (60.0, 70.0, 3.0),
        (114.0, 84.0, 2.5),
        (162.0, 30.0, 6.0),
        (24.0, 168.0, 5.0),
        (70.0, 160.0, 3.0),
    ];
    for &(x, y, r) in &blobs {
        draw_circle(x, y, r + 1.5, Color::new(C_FOAM.r, C_FOAM.g, C_FOAM.b, 0.5));
    }
    for &(x, y, r) in &blobs {
        draw_circle(x, y, r, C_GRANITE);
        if r > 5.0 {
            draw_circle(x - 1.0, y - 1.0, r - 3.0, C_GRASS);
            for k in 0..(r as i32 / 3) {
                let a = k as f32 * 2.4 + x;
                let d = (r - 5.0).max(0.0) * ((k as f32 * 0.37 + y * 0.1).sin() * 0.5 + 0.5);
                draw_rectangle((x + a.cos() * d).floor(), (y + a.sin() * d).floor(), 2.0, 2.0, C_PINE);
            }
        }
    }
    // Route.
    for (i, w) in MAP_NODES.windows(2).enumerate() {
        let open = i + 2 <= unlocked;
        let steps = ((w[1] - w[0]).length() / 3.0) as i32;
        for s in 1..steps {
            if s % 2 == 0 {
                continue;
            }
            let p = w[0].lerp(w[1], s as f32 / steps as f32);
            let c = if open { Color::new(1.0, 0.85, 0.45, 1.0) } else { Color::new(0.55, 0.62, 0.72, 0.9) };
            draw_rectangle(p.x.floor(), p.y.floor(), 2.0, 2.0, c);
        }
    }
    // Level islands with their own little lighthouse.
    for (i, &n) in MAP_NODES.iter().enumerate() {
        let num = i + 1;
        let locked = num > unlocked;
        if num == sel {
            let r = 12.5 + (t * 3.0).sin();
            draw_circle_lines(n.x, n.y, r, 1.0, Color::new(1.0, 0.85, 0.45, 0.9));
        }
        draw_circle(n.x, n.y + 1.0, 9.5, Color::new(C_FOAM.r, C_FOAM.g, C_FOAM.b, 0.6));
        draw_circle(n.x, n.y + 1.0, 8.0, if locked { Color::new(0.36, 0.34, 0.36, 1.0) } else { C_GRANITE });
        draw_circle(n.x - 0.5, n.y + 0.5, 5.5, if locked { Color::new(0.24, 0.27, 0.25, 1.0) } else { C_GRASS });
        draw_rectangle(n.x - 1.0, n.y - 4.0, 2.0, 5.0, Color::new(0.92, 0.92, 0.88, 1.0));
        draw_rectangle(n.x - 1.0, n.y - 2.0, 2.0, 1.0, Color::new(0.78, 0.18, 0.15, 1.0));
        let lamp = if locked { Color::new(0.3, 0.3, 0.35, 1.0) } else { Color::new(1.0, 0.9, 0.5, 1.0) };
        draw_rectangle(n.x - 1.0, n.y - 5.0, 2.0, 1.0, lamp);
        if !locked && num == unlocked {
            // A tiny sweeping beam on the next island to play.
            let a = t * 1.5;
            for s in 2..9 {
                let q = vec2(n.x, n.y - 5.0) + vec2(a.cos(), a.sin()) * s as f32;
                px(q.x, q.y, Color::new(1.0, 0.9, 0.5, 0.8 - s as f32 * 0.08));
            }
        }
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut app = App::new();
    loop {
        app.frame();
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn campaign_new_best_never_triggers_with_zero_saved() {
        assert!(!campaign_is_new_best(true, 0, 3, 0));
        assert!(!campaign_is_new_best(false, 5, 3, 0));
        assert!(!campaign_is_new_best(true, 5, 2, 2));
        assert!(campaign_is_new_best(true, 2, 3, 0));
        assert!(campaign_is_new_best(true, 2, 3, 2));
    }
}
