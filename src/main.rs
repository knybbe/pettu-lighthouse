//! Pettu Lighthouse — guide fishing boats past fog-hidden rocks, ration your
//! lamp oil and upgrade the keeper between nights.

mod audio;
mod daily;
mod nights;
mod platform;
mod render;
mod sim;
mod ui;

use macroquad::prelude::*;

use audio::{Audio, Sfx};
use daily::DailyBest;
use nights::{LIGHTHOUSE, RUN_NIGHTS};
use render::{Effects, LightParams, Renderer, View};
use sim::{Aim, BeamMode, BoatState, Keeper, LoseReason, Outcome, SimEvent, Stats, Upgrade, World};
use ui::{Align, Pointer, Ui, GOLD, RED};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const GIT_SHA: &str = env!("PETTU_GIT_SHA");
const MUTE_KEY: &str = "pettu-lighthouse-muted";
const RUN_KEY: &str = "pettu-lighthouse-run-v2";
const RUN_SHARE_URL: &str = "https://knybbe.github.io/pettu-lighthouse/";
/// World rect that must always be visible during play.
const FOCUS: Rect = Rect { x: -4.0, y: -4.0, w: nights::CORE + 8.0, h: nights::CORE + 8.0 };

// Accessibility action codes shared with JS via `pettu_sync` / `pettu_action`.
const ACT_START: i32 = 1;
const ACT_DAILY: i32 = 3;
const ACT_PAUSE: i32 = 4;
const ACT_RESUME: i32 = 5;
const ACT_MUTE: i32 = 6;
const ACT_RETRY: i32 = 7;
const ACT_TITLE: i32 = 8;
const ACT_SHARE: i32 = 10;
const ACT_MODE: i32 = 12;
const ACT_LAMP: i32 = 13;
const ACT_HORN: i32 = 14;
const ACT_LENS: i32 = 15;
/// arg = boat id + 1, or 0 for the harbour approach.
const ACT_TARGET: i32 = 16;
const ACT_PICK: i32 = 17;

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
    Play,
}

#[derive(Clone, Debug)]
enum Mode {
    Run,
    Daily { date: String, seed: u32, hash: u32 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Playing,
    /// Night finished, short pause before the panel.
    Ending,
    Upgrade,
    Over,
}

#[derive(Clone, Copy, Debug, Default)]
struct RunBest {
    score: u32,
    nights: usize,
}

impl RunBest {
    fn load() -> Option<RunBest> {
        let s = platform::store_get(RUN_KEY)?;
        let mut it = s.trim().split(',');
        let score = it.next()?.parse().ok()?;
        let nights = it.next()?.parse().ok()?;
        (score > 0).then_some(RunBest { score, nights })
    }
    fn save(&self) {
        platform::store_set(RUN_KEY, &format!("{},{}", self.score, self.nights));
    }
}

fn run_share_text(night_results: &[bool], score: u32, victory: bool) -> String {
    let row: String = night_results.iter().map(|&ok| if ok { "🌙" } else { "💥" }).collect();
    let won = night_results.iter().filter(|&&ok| ok).count();
    let head = if victory { "Kept the light all run" } else { "Keeper run" };
    format!("Pettu Lighthouse · {head}\n{row} {won}/{RUN_NIGHTS} nights · {score} pts\n{RUN_SHARE_URL}")
}

struct Pop {
    at: Vec2,
    t: f32,
    text: &'static str,
    color: Color,
}

struct Play {
    world: World,
    fx: Effects,
    mode: Mode,
    run_seed: u32,
    stats: Stats,
    /// Score banked from previous nights.
    banked: u32,
    /// Per-night result so far (true = won).
    night_results: Vec<bool>,
    phase: Phase,
    paused: bool,
    intro_t: f32,
    hint_t: f32,
    locked_once: f32,
    shake: f32,
    pops: Vec<Pop>,
    log_t: f32,
    end_t: f32,
    offers: Vec<Upgrade>,
    /// Keyboard cursor over targets (boat id, or None = harbour).
    cursor: Option<Option<usize>>,
    first_play: bool,
    new_best: bool,
    victory: bool,
}

impl Play {
    fn night_no(&self) -> usize {
        self.world.night.number
    }
    fn total_score(&self) -> u32 {
        self.banked + self.world.score
    }
}

struct Demo {
    world: World,
    fx: Effects,
    keeper: Keeper,
    seed: u32,
}

impl Demo {
    fn new(seed: u32) -> Self {
        let n = nights::generate(2, seed, &nights::difficulty(2));
        Demo { world: World::new(n, Stats::default()), fx: Effects::default(), keeper: Keeper::default(), seed }
    }
}

/// Screen layout for the night screen.
struct Layout {
    side: bool,
    hud: Rect,
    field: Rect,
    pause: Rect,
    mute: Rect,
    mode: Rect,
    lamp: Rect,
    horn: Rect,
    lens: Rect,
}

fn layout(sw: f32, sh: f32, k: f32) -> Layout {
    let side = sw > sh * 1.45 && sh < 640.0;
    let big_hud = !side && sw >= 760.0 && sh >= 700.0;
    let b = (if big_hud { 56.0 } else { 44.0 * k }).round();
    if side {
        let hw = (b + 48.0).round();
        let cw = (132.0 * k).round();
        let hud = Rect::new(0.0, 0.0, hw, sh);
        let field = Rect::new(hw, 0.0, sw - hw - cw, sh);
        let cx = sw - cw;
        let mh = (74.0 * k).round();
        let mode = Rect::new(cx + 8.0, sh - mh - 8.0, cw - 16.0, mh);
        let sbh = (54.0 * k).round().max(48.0);
        let gap = 6.0;
        let lamp = Rect::new(cx + 8.0, mode.y - sbh - gap, cw - 16.0, sbh);
        let horn = Rect::new(cx + 8.0, lamp.y - sbh - gap, cw - 16.0, sbh);
        let lens = Rect::new(cx + 8.0, horn.y - sbh - gap, cw - 16.0, sbh);
        Layout {
            side,
            hud,
            field,
            pause: Rect::new((hw - b) / 2.0, 6.0, b, b),
            mute: Rect::new((hw - b) / 2.0, sh - b - 6.0, b, b),
            mode,
            lamp,
            horn,
            lens,
        }
    } else {
        let hh = if big_hud { 116.0 } else { (94.0 * k).round() };
        let ch = if big_hud { 112.0 } else { (70.0 * k + 18.0).round() };
        let hud = Rect::new(0.0, 0.0, sw, hh);
        let field = Rect::new(0.0, hh, sw, sh - hh - ch);
        let cy = sh - ch + 9.0;
        let bh = ch - 18.0;
        let mw = if big_hud {
            288.0
        } else {
            (158.0 * k).round().min((sw * 0.39).round())
        };
        let gap = 8.0;
        let sbw = if big_hud {
            132.0
        } else {
            (72.0 * k).round().min(((sw - mw - 42.0) / 3.0).floor()).max(54.0)
        };
        let mode = Rect::new(sw - mw - 10.0, cy, mw, bh);
        let lamp = Rect::new(10.0, cy, sbw, bh);
        let horn = Rect::new(lamp.right() + gap, cy, sbw, bh);
        let lens = Rect::new(horn.right() + gap, cy, sbw, bh);
        Layout {
            side,
            hud,
            field,
            pause: Rect::new(8.0, 10.0, b, b),
            mute: Rect::new(sw - b - 8.0, 10.0, b, b),
            mode,
            lamp,
            horn,
            lens,
        }
    }
}

struct App {
    screen: Screen,
    best: Option<RunBest>,
    daily_date: String,
    daily_best: Option<DailyBest>,
    jump_daily: bool,
    audio: Audio,
    renderer: Renderer,
    debug: bool,
    speed: f32,
    start_night: usize,
    seed_override: Option<u32>,
    goal_override: Option<usize>,
    demo: Demo,
    play: Option<Play>,
    press_at: Option<Vec2>,
    time: f32,
    ready_sent: bool,
    ui: Ui,
    events: Vec<SimEvent>,
    ui_sig: String,
    a11y_sig: String,
    a11y_announce: Option<String>,
    a11y_ids: Vec<(i32, i32, String)>,
    focus_sig: String,
    aim_sig: String,
    touch_seen: bool,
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

fn clock_seed() -> u32 {
    let t = macroquad::miniquad::date::now();
    ((t * 1000.0) as u64 % 4_000_000_000) as u32 | 1
}

impl App {
    fn new() -> Self {
        let debug = platform::query_int("debug").unwrap_or(0) > 0;
        let speed = if debug { platform::query_int("speed").unwrap_or(1).clamp(1, 8) as f32 } else { 1.0 };
        let start_night = if debug { platform::query_int("night").unwrap_or(1).clamp(1, RUN_NIGHTS as i32) as usize } else { 1 };
        let seed_override = if debug { platform::query_int("seed").map(|v| v as u32) } else { None };
        let daily_param = platform::query_str("daily");
        let jump_daily = daily_param.is_some();
        let daily_date = daily_param.as_deref().and_then(daily::parse_date_override).unwrap_or_else(daily::today_utc_string);
        let daily_best = DailyBest::load_for(&daily_date);
        let muted = platform::store_get(MUTE_KEY).is_some_and(|s| s.trim() == "1");
        App {
            screen: Screen::Title,
            best: RunBest::load(),
            daily_date,
            daily_best,
            jump_daily,
            audio: Audio::new(muted),
            renderer: Renderer::new(),
            debug,
            speed,
            start_night,
            seed_override,
            goal_override: if debug { platform::query_int("goal").map(|v| (v as usize).max(1)) } else { None },
            demo: Demo::new(7),
            play: None,
            press_at: None,
            time: 0.0,
            ready_sent: false,
            ui: Ui::new(Pointer { pos: Vec2::ZERO, down: false, pressed: false, released: false, press_at: None, consumed: false }),
            events: Vec::new(),
            ui_sig: String::new(),
            a11y_sig: String::new(),
            a11y_announce: None,
            a11y_ids: Vec::new(),
            focus_sig: String::new(),
            aim_sig: String::new(),
            touch_seen: platform::coarse_pointer(),
        }
    }

    fn is_first_play(&self) -> bool {
        self.best.is_none() && self.daily_best.is_none()
    }

    fn log_state(&self) {
        let (name, extra) = match (self.screen, self.play.as_ref()) {
            (Screen::Title, _) | (_, None) => ("title", String::new()),
            (Screen::Play, Some(p)) => {
                let name = match p.phase {
                    Phase::Upgrade => "upgrade",
                    Phase::Over => "result",
                    _ => "night",
                };
                let mode = match &p.mode {
                    Mode::Run => r#""mode":"run""#.to_string(),
                    Mode::Daily { date, seed, hash } => format!(r#""mode":"daily","date":"{date}","seed":{seed},"hash":"{hash:08x}""#),
                };
                (name, format!(r#","night":{},"score":{},{mode}"#, p.night_no(), p.total_score()))
            }
        };
        dlog(self.debug, &format!(r#"{{"ev":"state","screen":"{name}"{extra}}}"#));
    }

    fn daily_button_label(&self) -> String {
        match self.daily_best.as_ref().filter(|b| b.saved > 0) {
            Some(b) => format!("Daily Storm · {} · {}/{}", self.daily_date, b.saved, b.total),
            None => format!("Daily Storm · {}", self.daily_date),
        }
    }

    fn log_buttons(&mut self) {
        let list: Vec<String> = self
            .ui
            .buttons
            .iter()
            .filter(|(id, _)| !id.starts_with("boat") && id != "harbour")
            .map(|(id, r)| format!(r#"{{"id":"{id}","x":{:.0},"y":{:.0},"w":{:.0},"h":{:.0}}}"#, r.x, r.y, r.w, r.h))
            .collect();
        let sig = list.join(",");
        if sig != self.ui_sig {
            dlog(true, &format!(r#"{{"ev":"ui","screen":"{:?}","buttons":[{sig}]}}"#, self.screen));
            self.ui_sig = sig;
        }
    }

    // ---------------------------------------------------------- flow

    fn begin_night(&mut self, mode: Mode, number: usize, run_seed: u32, stats: Stats, banked: u32, results: Vec<bool>) {
        let night = match &mode {
            Mode::Run => nights::night(number, run_seed, &nights::difficulty(number)),
            Mode::Daily { date, .. } => daily::daily_night(date).night,
        };
        let mut world = World::new(night, stats.clone());
        if let Some(g) = self.goal_override {
            world.night.goal = g;
        }
        let first_play = self.is_first_play() && number == 1 && matches!(mode, Mode::Run);
        let msg = match &mode {
            Mode::Run => format!("Night {number} of {RUN_NIGHTS}. Bring {} boats home.", world.night.goal),
            Mode::Daily { date, .. } => format!("Daily Storm {date}. Bring {} boats home.", world.night.goal),
        };
        dlog(
            self.debug,
            &format!(
                r#"{{"ev":"night","night":{number},"seed":{},"goal":{},"limit":{},"routes":{},"fog":{},"rocks":{},"tank":{:.0},"daily":{}}}"#,
                world.night.seed,
                world.night.goal,
                world.night.wreck_limit,
                world.night.routes.len(),
                world.fog.len(),
                world.rocks.len(),
                world.oil,
                matches!(mode, Mode::Daily { .. })
            ),
        );
        if let Mode::Daily { date, seed, hash } = &mode {
            dlog(self.debug, &format!(r#"{{"ev":"daily","date":"{date}","seed":{seed},"hash":"{hash:08x}","goal":{}}}"#, world.night.goal));
        }
        self.play = Some(Play {
            world,
            fx: Effects::default(),
            mode,
            run_seed,
            stats,
            banked,
            night_results: results,
            phase: Phase::Playing,
            paused: false,
            intro_t: 0.0,
            hint_t: 0.0,
            locked_once: -1.0,
            shake: 0.0,
            pops: Vec::new(),
            log_t: 0.0,
            end_t: 0.0,
            offers: Vec::new(),
            cursor: None,
            first_play,
            new_best: false,
            victory: false,
        });
        self.audio.play(Sfx::Click);
        self.a11y_announce = Some(msg);
        self.screen = Screen::Play;
        self.log_state();
    }

    fn start_run(&mut self) {
        let seed = self.seed_override.unwrap_or_else(clock_seed);
        self.begin_night(Mode::Run, self.start_night, seed, Stats::default(), 0, Vec::new());
    }

    fn start_daily(&mut self) {
        let dn = daily::daily_night(&self.daily_date);
        let mode = Mode::Daily { date: dn.date.clone(), seed: dn.seed, hash: dn.layout_hash };
        self.begin_night(mode, 0, dn.seed, Stats::default(), 0, Vec::new());
    }

    fn retry(&mut self) {
        let daily = self.play.as_ref().is_some_and(|p| matches!(p.mode, Mode::Daily { .. }));
        if daily {
            self.start_daily();
        } else {
            self.start_run();
        }
    }

    fn go_title(&mut self) {
        self.audio.play(Sfx::Click);
        self.play = None;
        self.screen = Screen::Title;
        self.log_state();
    }

    fn pick_upgrade(&mut self, i: usize) {
        let Some(p) = self.play.as_ref() else { return };
        if p.phase != Phase::Upgrade || i >= p.offers.len() {
            return;
        }
        let u = p.offers[i];
        let mut stats = p.stats.clone();
        stats.apply(u);
        let next = p.night_no() + 1;
        let (seed, banked, results) = (p.run_seed, p.total_score(), p.night_results.clone());
        dlog(self.debug, &format!(r#"{{"ev":"pick","id":"{}","night":{next}}}"#, u.id()));
        self.audio.play(Sfx::Chime);
        self.begin_night(Mode::Run, next, seed, stats, banked, results);
    }

    fn share(&mut self) {
        let Some(p) = self.play.as_ref() else { return };
        if p.phase != Phase::Over {
            return;
        }
        let txt = match &p.mode {
            Mode::Daily { date, .. } => {
                let res: Vec<bool> = p.world.boats.iter().filter(|b| b.state != BoatState::Sailing).map(|b| b.state == BoatState::Home).collect();
                daily::share_text(date, &res, p.world.outcome == Outcome::Won, p.world.stars(), p.world.time)
            }
            Mode::Run => run_share_text(&p.night_results, p.total_score(), p.victory),
        };
        platform::share(&txt);
        self.audio.play(Sfx::Click);
        dlog(self.debug, &format!(r#"{{"ev":"share","text":"{}"}}"#, json_escape(&txt)));
    }

    fn toggle_mute(&mut self) {
        let m = !self.audio.muted;
        self.audio.set_muted(m);
        platform::store_set(MUTE_KEY, if m { "1" } else { "0" });
        self.audio.play(Sfx::Click);
    }

    fn set_paused(&mut self, paused: bool) {
        if let Some(p) = self.play.as_mut() {
            if p.phase == Phase::Playing && p.paused != paused {
                p.paused = paused;
                self.audio.play(Sfx::Click);
                self.a11y_announce = Some(if paused { "Game paused." } else { "Game resumed." }.to_string());
                dlog(self.debug, &format!(r#"{{"ev":"pause","paused":{paused}}}"#));
            }
        }
    }

    /// Play-time controls shared by pointer, keyboard and accessibility buttons.
    fn control(&mut self, what: i32, arg: i32) {
        let debug = self.debug;
        let Some(p) = self.play.as_mut() else { return };
        if p.phase != Phase::Playing || p.paused {
            return;
        }
        let w = &mut p.world;
        match what {
            ACT_MODE => {
                w.toggle_mode();
                self.a11y_announce = Some(match w.mode {
                    BeamMode::Wide => "Wide flood: short reach, burns oil twice as fast.".to_string(),
                    BeamMode::Narrow => "Narrow focus: long reach, saves oil.".to_string(),
                });
                dlog(debug, &format!(r#"{{"ev":"mode","mode":"{}"}}"#, w.mode.name()));
            }
            ACT_LAMP => {
                w.toggle_lamp();
                self.a11y_announce = Some(if w.lamp_on { "Lamp on." } else { "Lamp off, saving oil." }.to_string());
                dlog(debug, &format!(r#"{{"ev":"lamp","on":{}}}"#, w.lamp_on));
            }
            ACT_HORN => {
                if w.foghorn(&mut self.events) {
                    self.audio.play(Sfx::Horn);
                }
            }
            ACT_LENS => {
                if w.park_lens() {
                    dlog(debug, &format!(r#"{{"ev":"lens","parked":{}}}"#, w.lens_angle.is_some()));
                }
            }
            ACT_TARGET => {
                if arg <= 0 {
                    w.set_aim(Aim::Point(nights::HARBOR + vec2(0.0, 14.0)));
                } else if w.boat(arg as usize - 1).is_some() {
                    w.set_aim(Aim::Boat(arg as usize - 1));
                    if p.locked_once < 0.0 {
                        p.locked_once = 0.0;
                    }
                }
            }
            _ => {}
        }
    }

    fn apply_a11y_actions(&mut self) {
        for (code, arg) in platform::take_actions() {
            match code {
                ACT_MUTE => self.toggle_mute(),
                ACT_START if self.screen == Screen::Title => {
                    self.audio.start();
                    if self.jump_daily {
                        self.jump_daily = false;
                        self.start_daily();
                    } else {
                        self.start_run();
                    }
                }
                ACT_DAILY if self.screen == Screen::Title => {
                    self.audio.start();
                    self.jump_daily = false;
                    self.start_daily();
                }
                ACT_PAUSE => self.set_paused(true),
                ACT_RESUME => self.set_paused(false),
                ACT_RETRY if self.screen == Screen::Play => self.retry(),
                ACT_TITLE if self.screen == Screen::Play => self.go_title(),
                ACT_SHARE => self.share(),
                ACT_PICK => self.pick_upgrade(arg.max(0) as usize),
                ACT_MODE | ACT_LAMP | ACT_HORN | ACT_LENS | ACT_TARGET => self.control(code, arg),
                _ => {}
            }
        }
    }

    fn sync_a11y(&mut self) {
        let snd_on = !self.audio.muted;
        // (label, code, arg, canvas id, aria-pressed)
        type B = (String, i32, i32, String, Option<bool>);
        let b = |label: &str, code: i32, arg: i32, id: &str| -> B { (label.to_string(), code, arg, id.to_string(), None) };
        let t = |label: &str, code: i32, id: &str, on: bool| -> B { (label.to_string(), code, 0, id.to_string(), Some(on)) };
        let (screen_name, buttons): (&str, Vec<B>) = match (self.screen, self.play.as_ref()) {
            (Screen::Title, _) | (_, None) => (
                "title",
                vec![b("Play", ACT_START, 0, "start"), b(&self.daily_button_label(), ACT_DAILY, 0, "daily"), t("Sound", ACT_MUTE, "mute", snd_on)],
            ),
            (Screen::Play, Some(p)) => match p.phase {
                _ if p.paused => (
                    "pause",
                    vec![
                        b("Resume", ACT_RESUME, 0, "Resume"),
                        b(if matches!(p.mode, Mode::Daily { .. }) { "Retry" } else { "Restart run" }, ACT_RETRY, 0, "Retry"),
                        b("Title screen", ACT_TITLE, 0, "Title"),
                        t("Sound", ACT_MUTE, "sound", snd_on),
                    ],
                ),
                Phase::Upgrade => {
                    let mut v: Vec<B> = p
                        .offers
                        .iter()
                        .enumerate()
                        .map(|(i, u)| b(&format!("{}: {}", u.title(), u.desc()), ACT_PICK, i as i32, &format!("up{i}")))
                        .collect();
                    v.push(t("Sound", ACT_MUTE, "mute", snd_on));
                    ("upgrade", v)
                }
                Phase::Over => (
                    "result",
                    vec![
                        b("Share", ACT_SHARE, 0, "Share"),
                        b(if matches!(p.mode, Mode::Daily { .. }) { "Retry" } else { "New run" }, ACT_RETRY, 0, "Retry"),
                        b("Title screen", ACT_TITLE, 0, "Title"),
                        t("Sound", ACT_MUTE, "mute", snd_on),
                    ],
                ),
                _ => {
                    let w = &p.world;
                    let mut v = vec![
                        b("Pause", ACT_PAUSE, 0, "pause"),
                        t("Wide flood beam", ACT_MODE, "mode", w.mode == BeamMode::Wide),
                        t("Lamp", ACT_LAMP, "lamp", w.lamp_on),
                    ];
                    if w.stats.has_horn() {
                        v.push(b("Foghorn: slow all boats", ACT_HORN, 0, "horn"));
                    }
                    if w.stats.has_lens() {
                        v.push(t("Second lens parked", ACT_LENS, "lens", w.lens_angle.is_some()));
                    }
                    for id in w.target_ids() {
                        v.push(b(&format!("Light boat {}", id + 1), ACT_TARGET, id as i32 + 1, &format!("boat{id}")));
                    }
                    v.push(b("Light the harbour approach", ACT_TARGET, 0, "harbour"));
                    v.push(t("Sound", ACT_MUTE, "mute", snd_on));
                    ("level", v)
                }
            },
        };
        let btns_json: Vec<String> = buttons
            .iter()
            .map(|(label, code, arg, id, pressed)| {
                let pr = pressed.map(|p| format!(r#","pressed":{p}"#)).unwrap_or_default();
                format!(r#"{{"label":"{}","code":{code},"arg":{arg},"id":"{id}"{pr}}}"#, json_escape(label))
            })
            .collect();
        self.a11y_ids = buttons.into_iter().map(|(_, c, a, id, _)| (c, a, id)).collect();
        let sig = format!(r#""screen":"{screen_name}","buttons":[{}]"#, btns_json.join(","));
        let announce = self.a11y_announce.take();
        if sig != self.a11y_sig || announce.is_some() {
            self.a11y_sig = sig.clone();
            let extra = announce.map(|m| format!(r#","announce":"{}""#, json_escape(&m))).unwrap_or_default();
            platform::sync(&format!("{{{sig}{extra}}}"));
        }
    }

    /// Focus ring on the canvas control (or boat) matching the focused hidden button.
    fn draw_focus(&mut self) {
        let focus = platform::focused().and_then(|(c, a)| {
            let id = self.a11y_ids.iter().find(|(ic, ia, _)| *ic == c && *ia == a).map(|(_, _, id)| id.clone())?;
            let r = self.ui.buttons.iter().rev().find(|(bid, _)| *bid == id).map(|(_, r)| *r)?;
            Some((id, r, c, a))
        });
        if let Some((_, r, _, _)) = &focus {
            ui::focus_ring(*r, self.ui.light_mode);
        }
        let sig = match &focus {
            Some((id, r, c, a)) => format!(
                r#"{{"ev":"focus","id":"{id}","code":{c},"arg":{a},"x":{:.0},"y":{:.0},"w":{:.0},"h":{:.0}}}"#,
                r.x, r.y, r.w, r.h
            ),
            None => r#"{"ev":"focus","id":null}"#.to_string(),
        };
        // Boats move every frame: only log when the focused id changes.
        let key = match &focus {
            Some((id, ..)) if id.starts_with("boat") => format!("boat:{id}"),
            _ => sig.clone(),
        };
        if key != self.focus_sig {
            dlog(self.debug, &sig);
            self.focus_sig = key;
        }
    }

    fn frame(&mut self) {
        let dt = get_frame_time().min(0.05);
        self.time += dt;
        let sw = screen_width();
        let sh = screen_height();
        self.ui.dpi = screen_dpi_scale();
        self.ui.k = (sw.min(sh) / 400.0).clamp(1.0, 1.38);
        self.ui.light_mode = platform::light_mode();
        self.ui.warm_fonts();
        self.read_pointer();
        self.ui.buttons.clear();
        self.events.clear();
        self.apply_a11y_actions();
        clear_background(if self.ui.light_mode {
            Color::new(0.14, 0.34, 0.47, 1.0)
        } else {
            Color::new(0.016, 0.03, 0.068, 1.0)
        });
        match self.screen {
            Screen::Title => self.title(dt, sw, sh),
            Screen::Play => self.night_screen(dt, sw, sh),
        }
        let rain = self.play.as_ref().map(|p| p.world.night.rain).unwrap_or(0.5);
        self.audio.update(rain);
        self.draw_focus();
        if self.ui.p.released {
            self.press_at = None;
        }
        if self.debug {
            self.log_buttons();
        }
        if !self.ready_sent {
            self.ready_sent = true;
            platform::ready();
            self.log_state();
        }
        self.sync_a11y();
    }

    fn read_pointer(&mut self) {
        if !touches().is_empty() {
            self.touch_seen = true;
        }
        let (mx, my) = mouse_position();
        let pressed = is_mouse_button_pressed(MouseButton::Left);
        if pressed {
            self.press_at = Some(vec2(mx, my));
        }
        self.ui.p = Pointer {
            pos: vec2(mx, my),
            down: is_mouse_button_down(MouseButton::Left),
            pressed,
            released: is_mouse_button_released(MouseButton::Left),
            press_at: self.press_at,
            consumed: false,
        };
    }

    // ------------------------------------------------------------- title

    fn title(&mut self, dt: f32, sw: f32, sh: f32) {
        let d = &mut self.demo;
        d.keeper.act(&mut d.world);
        let mut ev = Vec::new();
        d.world.update(dt, &mut ev);
        for e in &ev {
            if let SimEvent::Wreck(_, at) = e {
                d.fx.wreck(*at, 7);
            }
        }
        d.fx.update(dt);
        if d.world.outcome != Outcome::Playing && d.world.boats.iter().all(|b| b.done_t > 3.0) {
            *d = Demo::new(d.seed.wrapping_add(1));
        }
        let k = self.ui.k;
        let light_mode = self.ui.light_mode;
        let view = View::fit(vec2(sw, sh), self.ui.dpi, Rect::new(0.0, 0.0, sw, sh), FOCUS);
        draw_world(&mut self.renderer, &d.world, &d.fx, &view, self.time, false, if light_mode { 0.96 } else { 0.72 }, light_mode, 0.0);

        let daily_label = self.daily_button_label();
        let best = self.best;
        let muted = self.audio.muted;
        let jump_daily = self.jump_daily;
        let u = &mut self.ui;
        let pal = u.pal();
        let title = "PETTU LIGHTHOUSE";
        let base = u.text_size(title, 10.0).x / 10.0;
        let size = ((sw * 0.86) / base).min(56.0 * k);
        let cy = if sh < 450.0 { sh * 0.24 } else { sh * 0.28 };
        let band_top = (cy - size * 1.9).max(8.0);
        let band_h = (cy + size * 1.8 - band_top).max(size * 3.5);
        draw_rectangle(0.0, band_top, sw, band_h, pal.band);
        if light_mode {
            draw_rectangle(0.0, band_top, sw, 1.5, pal.bar_edge);
            draw_rectangle(0.0, band_top + band_h - 1.5, sw, 1.5, pal.bar_edge);
        }
        u.pill("PREVIEW", sw / 2.0, cy - size * 1.15, (12.0 * k).max(11.0), Align::Center);
        u.text_shadow(title, sw / 2.0, cy, size, pal.gold, Align::Center);
        u.text_shadow(
            "Särkisalo archipelago · five stormy nights",
            sw / 2.0,
            cy + size * 1.05,
            (size * 0.34).max(15.0).min(sw / 25.0).max(13.0),
            pal.ink,
            Align::Center,
        );

        let blink = 0.62 + 0.38 * (self.time * 3.0).sin().abs();
        let prompt = if jump_daily { "Tap to play Daily Storm" } else { "Tap to start a run" };
        let prompt_y = if sh < 450.0 { sh * 0.52 } else { sh * 0.58 };
        let pw = u.text_size(prompt, 24.0 * k).x + 24.0;
        let sub = "Tap boats to light their way home. Mind the oil.";
        let ss = (15.0 * k).min((sw - 28.0) / (u.text_size(sub, 10.0).x / 10.0)).max(12.0);
        if light_mode {
            let card_w = (pw.max(u.text_size(sub, ss).x + 28.0) + 16.0).min(sw - 16.0);
            let card_h = if best.is_some() { 94.0 * k } else { 70.0 * k };
            let cr = Rect::new(sw / 2.0 - card_w / 2.0, prompt_y - 22.0 * k, card_w, card_h);
            draw_rectangle(cr.x, cr.y, cr.w, cr.h, pal.band);
            draw_rectangle_lines(cr.x, cr.y, cr.w, cr.h, 1.5, pal.bar_edge);
        }
        u.buttons.push(("start".to_string(), Rect::new(sw / 2.0 - pw / 2.0, prompt_y - 18.0 * k, pw, 36.0 * k)));
        let prompt_col = if light_mode {
            Color::new(pal.ink.r, pal.ink.g, pal.ink.b, blink)
        } else {
            Color::new(1.0, 1.0, 1.0, blink)
        };
        u.text_shadow(prompt, sw / 2.0, prompt_y, 24.0 * k, prompt_col, Align::Center);
        u.text_shadow(sub, sw / 2.0, prompt_y + 28.0 * k, ss, pal.ink_dim, Align::Center);
        let mut y = prompt_y + 52.0 * k;
        if let Some(b) = best {
            let line = format!("Best run: {} pts · {}/{} nights", b.score, b.nights, RUN_NIGHTS);
            u.text_shadow(&line, sw / 2.0, y, 15.0 * k, pal.gold, Align::Center);
            y += 22.0 * k;
        }
        let daily_h = (46.0 * k).round();
        let daily_w = (sw - 32.0).min(350.0 * k);
        let daily_y = y.min(sh - daily_h - 32.0);
        let daily_r = Rect::new((sw - daily_w) / 2.0, daily_y, daily_w, daily_h);
        let daily_clicked = u.button_primary("daily", daily_r, &daily_label);
        let b = 44.0 * k;
        let mute_r = Rect::new(sw - b - 6.0, 6.0, b, b);
        let mute_clicked = u.button_frame("mute", mute_r);
        ui::icon_speaker(mute_r, pal.ink, muted, pal.red);
        if light_mode {
            draw_rectangle(0.0, sh - 26.0, sw, 26.0, Color::new(0.93, 0.965, 1.0, 0.85));
            draw_rectangle(0.0, sh - 26.0, sw, 1.0, pal.bar_edge);
        }
        let badge = format!("v{VERSION} · {GIT_SHA}");
        let foot_col = if light_mode { pal.ink_dim } else { Color::new(0.78, 0.83, 0.92, 0.88) };
        u.text(&badge, 10.0, sh - 13.0, 14.5, foot_col, Align::Left);
        u.text("Newborg Game Labs", sw - 10.0, sh - 13.0, 14.5, foot_col, Align::Right);

        let on_btn = self.press_at.is_some_and(|p| daily_r.contains(p) || mute_r.contains(p));
        let go = (self.ui.p.released && self.press_at.is_some() && !on_btn)
            || is_key_pressed(KeyCode::Enter)
            || is_key_pressed(KeyCode::Space)
            || is_key_pressed(KeyCode::KpEnter);
        if mute_clicked || is_key_pressed(KeyCode::M) {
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
            } else {
                self.start_run();
            }
        }
    }

    // ------------------------------------------------------------- night

    fn handle_events(&mut self, p: &mut Play) {
        for e in self.events.clone() {
            match e {
                SimEvent::Spawn(id) => {
                    self.audio.play(Sfx::Horn);
                    dlog(self.debug, &format!(r#"{{"ev":"spawn","id":{id}}}"#));
                }
                SimEvent::Home(id) => {
                    self.audio.play(Sfx::Chime);
                    p.fx.saved(nights::HARBOR);
                    p.pops.push(Pop { at: nights::HARBOR, t: 0.0, text: "+ home", color: GOLD });
                    dlog(self.debug, &format!(r#"{{"ev":"home","id":{id},"home":{},"score":{}}}"#, p.world.home, p.total_score()));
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
                    dlog(self.debug, &format!(r#"{{"ev":"wreck","id":{id},"lost":true,"wrecks":{}}}"#, p.world.wrecks));
                }
                SimEvent::Flash => self.audio.play(Sfx::Thunder),
                SimEvent::OilOut => {
                    p.pops.push(Pop { at: LIGHTHOUSE, t: 0.0, text: "Out of oil!", color: RED });
                    self.a11y_announce = Some("The lamp is out of oil.".to_string());
                    dlog(self.debug, r#"{"ev":"oilout"}"#);
                }
                SimEvent::Horn => dlog(self.debug, r#"{"ev":"horn"}"#),
            }
        }
    }

    fn night_finished(&mut self, p: &mut Play) {
        let won = p.world.outcome == Outcome::Won;
        let n = p.night_no();
        if won {
            self.audio.play(Sfx::Win);
            dlog(self.debug, &format!(r#"{{"ev":"win","night":{n},"home":{},"wrecks":{},"score":{},"oil":{:.0}}}"#, p.world.home, p.world.wrecks, p.total_score(), p.world.oil));
        } else {
            self.audio.play(Sfx::Lose);
            let reason = match p.world.lose_reason {
                Some(LoseReason::Dawn) => "dawn",
                _ => "wrecks",
            };
            dlog(self.debug, &format!(r#"{{"ev":"lose","night":{n},"reason":"{reason}","home":{},"wrecks":{},"score":{}}}"#, p.world.home, p.world.wrecks, p.total_score()));
        }
        match p.mode.clone() {
            Mode::Daily { date, .. } => {
                let cand = DailyBest { date, saved: p.world.home, total: p.world.night.goal, stars: p.world.stars(), secs: p.world.time.round() as u32 };
                if cand.qualifies_as_new_best(self.daily_best.as_ref()) {
                    p.new_best = true;
                    cand.save();
                    self.daily_best = Some(cand);
                }
                self.a11y_announce = Some(if won {
                    format!("Daily Storm safe! {} boats home, {} stars.", p.world.home, p.world.stars())
                } else {
                    format!("Lost in the storm. {} of {} boats home.", p.world.home, p.world.night.goal)
                });
            }
            Mode::Run => {
                p.night_results.push(won);
                if won && n < RUN_NIGHTS {
                    p.offers = p.stats.offers(p.run_seed ^ (n as u32 * 7919));
                    let ids: Vec<String> = p.offers.iter().map(|u| format!("\"{}\"", u.id())).collect();
                    dlog(self.debug, &format!(r#"{{"ev":"offers","night":{n},"list":[{}]}}"#, ids.join(",")));
                    self.a11y_announce = Some(format!("Night {n} safe! Pick a keeper upgrade."));
                } else {
                    p.victory = won;
                    let nights_won = p.night_results.iter().filter(|&&w| w).count();
                    let score = p.total_score();
                    if score > 0 && self.best.is_none_or(|b| score > b.score) {
                        p.new_best = true;
                        let b = RunBest { score, nights: nights_won };
                        b.save();
                        self.best = Some(b);
                    }
                    dlog(self.debug, &format!(r#"{{"ev":"over","victory":{won},"score":{score},"nights":{nights_won}}}"#));
                    self.a11y_announce = Some(if won {
                        format!("Every night kept! Run score {score}.")
                    } else {
                        format!("Run over on night {n}. Score {score}.")
                    });
                }
            }
        }
    }

    fn night_screen(&mut self, dt: f32, sw: f32, sh: f32) {
        let Some(mut p) = self.play.take() else {
            self.screen = Screen::Title;
            return;
        };
        let k = self.ui.k;
        let lay = layout(sw, sh, k);
        let field = lay.field;
        let view = View::fit(vec2(sw, sh), self.ui.dpi, Rect::new(field.x + 2.0, field.y + 2.0, field.w - 4.0, field.h - 4.0), FOCUS);
        let playing = p.phase == Phase::Playing && !p.paused;

        // ---- simulate
        if !p.paused {
            let total = dt * self.speed;
            let steps = (total / (1.0 / 30.0)).ceil().max(1.0) as usize;
            let before = p.world.outcome;
            for _ in 0..steps {
                p.world.update(total / steps as f32, &mut self.events);
            }
            self.handle_events(&mut p);
            self.events.clear();
            p.intro_t += dt;
            p.hint_t += dt;
            if p.locked_once >= 0.0 {
                p.locked_once += dt;
            }
            p.fx.update(dt);
            p.shake = (p.shake - dt * 2.5).max(0.0);
            for pop in &mut p.pops {
                pop.t += dt;
            }
            p.pops.retain(|q| q.t < 1.6);
            if before == Outcome::Playing && p.world.outcome != Outcome::Playing {
                p.phase = Phase::Ending;
                p.end_t = 0.0;
                self.night_finished(&mut p);
            }
            if p.phase == Phase::Ending {
                p.end_t += dt;
                if p.end_t > 1.4 {
                    p.phase = if p.offers.is_empty() { Phase::Over } else { Phase::Upgrade };
                    self.play = Some(p);
                    self.log_state();
                    p = self.play.take().unwrap();
                }
            }
        }

        // ---- telemetry
        if self.debug {
            self.telemetry(&mut p, &view, dt);
        }

        // ---- draw world
        let mut v = view;
        if p.shake > 0.0 {
            let s = p.shake * p.shake * 3.0 * v.zoom.min(3.0);
            v.offset += vec2((self.time * 71.0).sin() * s, (self.time * 53.0).cos() * s);
        }
        let field_top_px = ((field.y - v.offset.y) / v.zoom).max(0.0);
        draw_world(&mut self.renderer, &p.world, &p.fx, &v, self.time, true, 1.0, self.ui.light_mode, field_top_px);
        self.draw_overlays(&mut p, &v, k);

        // ---- pointer: tap a boat to lock on, tap sea to aim there, drag to sweep
        let ptr_world = playing && !self.ui.buttons.iter().any(|(id, r)| !id.starts_with("boat") && id != "harbour" && r.contains(self.ui.p.pos));
        let in_field = |q: Vec2| field.contains(q) && !lay.mode.contains(q) && !lay.lamp.contains(q) && !lay.horn.contains(q) && !lay.lens.contains(q);
        if ptr_world {
            if let Some(start) = self.press_at.filter(|s| in_field(*s)) {
                let pos = self.ui.p.pos;
                let moved = (pos - start).length() > 22.0;
                if self.ui.p.down && moved {
                    p.world.set_aim(Aim::Point(v.to_world(pos)));
                } else if self.ui.p.released && !moved {
                    let hit = p
                        .world
                        .sailing()
                        .map(|b| (b.id, (v.to_screen(b.pos) - pos).length()))
                        .filter(|&(_, d)| d < (32.0f32).max(v.zoom * 12.0))
                        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
                    match hit {
                        Some((id, _)) => {
                            p.world.set_aim(Aim::Boat(id));
                            if p.locked_once < 0.0 {
                                p.locked_once = 0.0;
                            }
                        }
                        None => p.world.set_aim(Aim::Point(v.to_world(pos))),
                    }
                }
            }
        }

        // ---- keyboard targeting: arrows cycle, Enter/Space selects
        if playing {
            let mut targets: Vec<Option<usize>> = p.world.target_ids().into_iter().map(Some).collect();
            targets.push(None);
            let cur = p.cursor.and_then(|c| targets.iter().position(|&t| t == c));
            let fwd = is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::Down);
            let back = is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::Up);
            if fwd || back {
                let n = targets.len();
                let i = match cur {
                    None => 0,
                    Some(i) if fwd => (i + 1) % n,
                    Some(i) => (i + n - 1) % n,
                };
                p.cursor = Some(targets[i]);
            } else if p.cursor.is_some() && cur.is_none() {
                p.cursor = None;
            }
            if let Some(c) = p.cursor {
                if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::KpEnter) {
                    self.play = Some(p);
                    self.control(ACT_TARGET, c.map(|id| id as i32 + 1).unwrap_or(0));
                    p = self.play.take().unwrap();
                }
            }
        }

        // ---- HUD & controls
        let mut action: Option<i32> = None;
        self.draw_hud(&p, &lay, k, &mut action);
        if playing {
            for (key, act) in [(KeyCode::F, ACT_MODE), (KeyCode::O, ACT_LAMP), (KeyCode::H, ACT_HORN), (KeyCode::L, ACT_LENS)] {
                if is_key_pressed(key) {
                    action = Some(act);
                }
            }
        }
        if is_key_pressed(KeyCode::P) || is_key_pressed(KeyCode::Escape) {
            action = Some(if p.paused { ACT_RESUME } else { ACT_PAUSE });
        }
        if is_key_pressed(KeyCode::M) {
            action = Some(ACT_MUTE);
        }

        // ---- overlays: pause, upgrade picker, result
        let mut pick = None;
        if p.paused {
            self.draw_pause(&p, field, k, &mut action);
        } else if p.phase == Phase::Upgrade {
            pick = self.draw_upgrade(&p, field, k);
        } else if p.phase == Phase::Over {
            self.draw_result(&p, field, k, &mut action);
        }

        self.play = Some(p);
        if let Some(i) = pick {
            self.pick_upgrade(i);
        }
        match action {
            Some(ACT_PAUSE) => self.set_paused(true),
            Some(ACT_RESUME) => self.set_paused(false),
            Some(ACT_MUTE) => self.toggle_mute(),
            Some(ACT_RETRY) => self.retry(),
            Some(ACT_TITLE) => self.go_title(),
            Some(ACT_SHARE) => self.share(),
            Some(a) => self.control(a, 0),
            None => {}
        }
    }

    fn telemetry(&mut self, p: &mut Play, view: &View, dt: f32) {
        let w = &p.world;
        let aim = match w.aim {
            Aim::None => "null".to_string(),
            Aim::Boat(id) => format!(r#"{{"kind":"boat","id":{id}}}"#),
            Aim::Point(q) => {
                let s = view.to_screen(q);
                format!(r#"{{"kind":"point","x":{:.1},"y":{:.1}}}"#, s.x, s.y)
            }
        };
        let aim_sig = aim.split(",\"x\"").next().unwrap_or("").to_string();
        if aim_sig != self.aim_sig {
            dlog(true, &format!(r#"{{"ev":"aim","aim":{aim}}}"#));
            self.aim_sig = aim_sig;
        }
        p.log_t += dt;
        if p.log_t < 0.2 {
            return;
        }
        p.log_t = 0.0;
        let lh = view.to_screen(LIGHTHOUSE);
        let list: Vec<String> = w
            .boats
            .iter()
            .filter(|b| b.state == BoatState::Sailing)
            .map(|b| {
                let s = view.to_screen(b.pos);
                format!(
                    r#"{{"id":{},"x":{:.1},"y":{:.1},"lit":{},"steer":{},"danger":{},"state":"sailing"}}"#,
                    b.id,
                    s.x,
                    s.y,
                    b.lit,
                    b.steering(),
                    if b.danger.is_finite() { format!("{:.2}", b.danger) } else { "null".into() }
                )
            })
            .collect();
        let fog: Vec<String> = w
            .fog
            .iter()
            .map(|f| {
                let s = view.to_screen(f.pos);
                format!(r#"{{"x":{:.0},"y":{:.0},"r":{:.0}}}"#, s.x, s.y, f.r * view.zoom)
            })
            .collect();
        let visible = w.rocks.iter().filter(|r| r.visible()).count();
        let fogged = w.rocks.iter().filter(|r| r.fogged).count();
        let cursor = match p.cursor {
            Some(Some(id)) => id.to_string(),
            Some(None) => "\"harbour\"".into(),
            None => "null".into(),
        };
        dlog(
            true,
            &format!(
                r#"{{"ev":"boats","t":{:.2},"night":{},"phase":"{:?}","paused":{},"oil":{:.1},"tank":{:.0},"mode":"{}","lamp":{},"beam":{:.3},"aim":{aim},"cursor":{cursor},"lens":{},"lh":[{:.1},{:.1}],"zoom":{:.2},"home":{},"goal":{},"wrecks":{},"limit":{},"score":{},"rocks":{{"n":{},"visible":{visible},"fogged":{fogged}}},"fog":[{}],"list":[{}]}}"#,
                w.time,
                w.night.number,
                p.phase,
                p.paused,
                w.oil,
                w.tank(),
                w.mode.name(),
                w.beam_on(),
                w.beam_angle,
                w.lens_angle.is_some(),
                lh.x,
                lh.y,
                view.zoom,
                w.home,
                w.night.goal,
                w.wrecks,
                w.night.wreck_limit,
                p.total_score(),
                w.rocks.len(),
                fog.join(","),
                list.join(",")
            ),
        );
    }

    /// Screen-space cues: harbour label, lock ring, aim marker, danger "!", keyboard cursor, hints.
    fn draw_overlays(&mut self, p: &mut Play, v: &View, k: f32) {
        let u = &mut self.ui;
        let light_mode = u.light_mode;
        let t = self.time;
        let w = &p.world;
        let ring = (11.5 * v.zoom).max(22.0);

        // Harbour marker: crisp "HARBOUR" badge on the south shore + glowing arrow into the basin.
        let h_lbl = v.to_screen(vec2(nights::HARBOR.x, 99.5));
        let h_sz = (14.0 * k).clamp(13.5, 18.5);
        let h_tw = u.text_size("HARBOUR", h_sz).x;
        let h_bw = (h_tw + 12.0).round();
        let h_bh = (h_sz * 0.92).round().max(13.0);
        let h_bg = if light_mode {
            Color::new(0.95, 0.98, 1.0, 0.88)
        } else {
            Color::new(0.02, 0.05, 0.11, 0.82)
        };
        let h_fg = if light_mode {
            Color::new(0.46, 0.25, 0.01, 1.0)
        } else {
            Color::new(1.0, 0.86, 0.44, 0.96)
        };
        let h_edge = if light_mode {
            Color::new(0.56, 0.34, 0.04, 0.80)
        } else {
            Color::new(1.0, 0.82, 0.38, 0.72)
        };
        draw_rectangle(h_lbl.x - h_bw / 2.0, h_lbl.y - h_bh / 2.0, h_bw, h_bh, h_bg);
        draw_rectangle_lines(h_lbl.x - h_bw / 2.0, h_lbl.y - h_bh / 2.0, h_bw, h_bh, 1.5, h_edge);
        u.text("HARBOUR", h_lbl.x, h_lbl.y, h_sz, h_fg, Align::Center);
        let bob = (t * 3.0).sin() * 2.0;
        let tip_y = h_lbl.y + h_bh / 2.0 + 6.0 * k + bob;
        let base_y = h_lbl.y + h_bh / 2.0 + 1.5 * k + bob;
        draw_triangle(
            vec2(h_lbl.x - 4.5 * k, base_y),
            vec2(h_lbl.x + 4.5 * k, base_y),
            vec2(h_lbl.x, tip_y),
            Color::new(1.0, 0.82, 0.34, 0.92),
        );

        for b in w.sailing() {
            let s = v.to_screen(b.pos);
            u.buttons.push((format!("boat{}", b.id), Rect::new(s.x - ring, s.y - ring, ring * 2.0, ring * 2.0)));
            if b.in_danger() && p.phase == Phase::Playing {
                let a = if b.danger < 2.0 { 0.65 + 0.35 * (t * 10.0).sin() } else { 0.92 };
                let br = (10.5 * k).round();
                let y = s.y - ring - br - 3.0;
                draw_circle(s.x, y, br + 1.8, Color::new(0.02, 0.03, 0.08, 0.85 * a));
                draw_circle(s.x, y, br, Color::new(0.86, 0.14, 0.10, 0.96 * a));
                draw_circle_lines(s.x, y, br, 1.8, Color::new(1.0, 0.96, 0.90, 0.95 * a));
                u.text("!", s.x, y, 18.0 * k, Color::new(1.0, 0.98, 0.94, a), Align::Center);
            }
        }
        let hs = v.to_screen(nights::HARBOR + vec2(0.0, 14.0));
        u.buttons.push(("harbour".to_string(), Rect::new(hs.x - ring, hs.y - ring, ring * 2.0, ring * 2.0)));
        match w.aim {
            Aim::Boat(id) => {
                if let Some(b) = w.boat(id) {
                    let s = v.to_screen(b.pos);
                    let r = ring * 0.92;
                    for i in 0..4 {
                        let a = t * 2.0 + i as f32 * std::f32::consts::FRAC_PI_2;
                        let a0 = vec2(a.cos(), a.sin());
                        let a1 = vec2((a + 0.72).cos(), (a + 0.72).sin());
                        draw_line(
                            s.x + a0.x * r,
                            s.y + a0.y * r,
                            s.x + a1.x * r,
                            s.y + a1.y * r,
                            4.5,
                            Color::new(0.02, 0.04, 0.09, 0.82),
                        );
                        draw_line(s.x + a0.x * r, s.y + a0.y * r, s.x + a1.x * r, s.y + a1.y * r, 2.6, GOLD);
                    }
                }
            }
            Aim::Point(q) => {
                let s = v.to_screen(q);
                let r = 8.0 * k;
                let halo = Color::new(0.02, 0.04, 0.09, 0.78);
                draw_circle_lines(s.x, s.y, r, 3.6, halo);
                draw_circle_lines(s.x, s.y, r, 2.0, Color::new(1.0, 0.86, 0.40, 0.96));
                for (p0, p1) in [
                    (vec2(s.x - r * 1.6, s.y), vec2(s.x - r * 0.6, s.y)),
                    (vec2(s.x + r * 0.6, s.y), vec2(s.x + r * 1.6, s.y)),
                    (vec2(s.x, s.y - r * 1.6), vec2(s.x, s.y - r * 0.6)),
                    (vec2(s.x, s.y + r * 0.6), vec2(s.x, s.y + r * 1.6)),
                ] {
                    draw_line(p0.x, p0.y, p1.x, p1.y, 3.8, halo);
                    draw_line(p0.x, p0.y, p1.x, p1.y, 2.2, GOLD);
                }
            }
            Aim::None => {}
        }
        if let Some(c) = p.cursor {
            let target = match c {
                Some(id) => w.boat(id).map(|b| b.pos),
                None => Some(nights::HARBOR + vec2(0.0, 14.0)),
            };
            if let Some(q) = target {
                let s = v.to_screen(q);
                ui::focus_ring(Rect::new(s.x - ring, s.y - ring, ring * 2.0, ring * 2.0), light_mode);
            }
        }
        for pop in &p.pops {
            let s = v.to_screen(pop.at) - vec2(0.0, 16.0 * k + pop.t * 26.0);
            let a = (1.6 - pop.t).min(1.0);
            u.text_shadow(pop.text, s.x, s.y, 16.0 * k, Color::new(pop.color.r, pop.color.g, pop.color.b, a), Align::Center);
        }
    }

    fn draw_hud(&mut self, p: &Play, lay: &Layout, k: f32, action: &mut Option<i32>) {
        let muted = self.audio.muted;
        let touch = self.touch_seen;
        let u = &mut self.ui;
        let pal = u.pal();
        let light_mode = u.light_mode;
        let w = &p.world;
        let field = lay.field;
        let fcx = field.center().x;
        let playing = p.phase == Phase::Playing && !p.paused;

        // Intro banner.
        if p.intro_t < 3.4 && p.phase == Phase::Playing {
            let a = (3.4 - p.intro_t).min(1.0) * (p.intro_t * 3.0).min(1.0);
            let cy = field.y + field.h * 0.2;
            let title = match &p.mode {
                Mode::Run => nights::night_title(&w.night),
                Mode::Daily { date, .. } => format!("Daily Storm · {date}"),
            };
            let line = format!("Bring {} boats home · {} wrecks end the night", w.night.goal, w.night.wreck_limit);
            let ts = (24.0 * k).min(field.w * 0.9 / (u.text_size(&title, 10.0).x / 10.0));
            let ls = (15.5 * k).min(field.w * 0.92 / (u.text_size(&line, 10.0).x / 10.0));
            draw_rectangle(field.x, cy - ts * 1.1, field.w, ts * 2.9, Color::new(pal.band.r, pal.band.g, pal.band.b, pal.band.a * a));
            u.text_shadow(&title, fcx, cy, ts, Color::new(pal.gold.r, pal.gold.g, pal.gold.b, a), Align::Center);
            u.text_shadow(&line, fcx, cy + ts * 1.15, ls, Color::new(pal.ink.r, pal.ink.g, pal.ink.b, a), Align::Center);
        }
        // First-night hint.
        if p.first_play && playing && p.intro_t > 1.0 {
            let msg = if p.locked_once < 0.0 && p.hint_t < 25.0 {
                Some(if touch { "Tap a boat to light its way home" } else { "Click a boat to light its way home" })
            } else if (0.0..6.0).contains(&p.locked_once) {
                Some("FOCUS reaches far · FLOOD is wide but burns 2x oil")
            } else {
                None
            };
            if let Some(msg) = msg {
                let a = 0.75 + 0.25 * (self.time * 3.0).sin();
                let ms = (17.5 * k).min((field.w - 28.0) / (u.text_size(msg, 10.0).x / 10.0));
                let bw = u.text_size(msg, ms).x + 24.0;
                let y = field.bottom() - 30.0 * k;
                draw_rectangle(fcx - bw / 2.0, y - 17.0 * k, bw, 34.0 * k, pal.band);
                if light_mode {
                    draw_rectangle_lines(fcx - bw / 2.0, y - 17.0 * k, bw, 34.0 * k, 1.5, pal.bar_edge);
                }
                let hc = if light_mode { pal.ink } else { Color::new(1.0, 0.9, 0.6, 1.0) };
                u.text_shadow(msg, fcx, y, ms, Color::new(hc.r, hc.g, hc.b, a), Align::Center);
            }
        }

        // Bars.
        let sw = screen_width();
        let sh = screen_height();
        if lay.side {
            draw_rectangle(0.0, 0.0, lay.hud.w, sh, pal.bar);
            draw_rectangle(lay.hud.w - 1.5, 0.0, 1.5, sh, pal.bar_edge);
            let cx0 = field.right();
            draw_rectangle(cx0, 0.0, sw - cx0, sh, pal.bar);
            draw_rectangle(cx0, 0.0, 1.5, sh, pal.bar_edge);
        } else {
            draw_rectangle(0.0, 0.0, sw, lay.hud.h, pal.bar);
            draw_rectangle(0.0, lay.hud.h - 1.5, sw, 1.5, pal.bar_edge);
            draw_rectangle(0.0, field.bottom(), sw, sh - field.bottom(), pal.bar);
            draw_rectangle(0.0, field.bottom(), sw, 1.5, pal.bar_edge);
        }
        if u.button_frame("pause", lay.pause) {
            *action = Some(if p.paused { ACT_RESUME } else { ACT_PAUSE });
        }
        ui::icon_pause(lay.pause, pal.ink);
        if u.button_frame("mute", lay.mute) {
            *action = Some(ACT_MUTE);
        }
        ui::icon_speaker(lay.mute, pal.ink, muted, pal.red);

        let (night_txt, night_cap) = match p.mode {
            Mode::Run => (format!("N{}/{}", w.night.number, RUN_NIGHTS), "NIGHT"),
            Mode::Daily { .. } => ("DAILY".to_string(), "STORM"),
        };
        let home_txt = format!("{}/{}", w.home, w.night.goal);
        let wreck_txt = format!("{}/{}", w.wrecks, w.night.wreck_limit);
        let score_txt = format!("{}", p.total_score());
        let home_col = if w.home + 1 >= w.night.goal { pal.gold } else { pal.ink };
        let wcol = if w.wrecks + 1 >= w.night.wreck_limit && w.wrecks > 0 { pal.red } else { pal.ink };
        let oil_frac = (w.oil / w.tank()).clamp(0.0, 1.0);
        let oil_col = if oil_frac < 0.2 { pal.red } else { pal.oil };
        if lay.side {
            let cx = lay.hud.w / 2.0;
            let ts = (20.0 * k).min(lay.hud.w * 0.25).max(19.0);
            let cap_sz = (18.5 * k).clamp(18.0, 22.0);
            let top = lay.pause.bottom() + 13.0;
            let step = ((lay.mute.y - top - 94.0) / 4.0).clamp(33.0, 44.0);
            let mut y = top;
            u.text(&night_txt, cx, y, ts, pal.gold, Align::Center);
            u.text(night_cap, cx, y + 15.0, cap_sz, pal.ink_dim, Align::Center);
            y += step;
            let hw = u.text_size(&home_txt, ts).x;
            ui::icon_boat(cx - hw * 0.5 - 7.0, y, 12.0, home_col);
            u.text(&home_txt, cx + 6.0, y, ts, home_col, Align::Center);
            u.text("HOME", cx, y + 15.0, cap_sz, pal.ink_dim, Align::Center);
            y += step;
            let ww = u.text_size(&wreck_txt, ts).x;
            ui::icon_wreck(cx - ww * 0.5 - 7.0, y, 11.0, pal.red);
            u.text(&wreck_txt, cx + 6.0, y, ts, wcol, Align::Center);
            u.text("WRECKS", cx, y + 15.0, cap_sz, pal.ink_dim, Align::Center);
            y += step;
            u.text(&score_txt, cx, y, ts, pal.ink, Align::Center);
            u.text("SCORE", cx, y + 15.0, cap_sz, pal.ink_dim, Align::Center);
            // Vertical oil gauge.
            let gw = 16.0;
            let gtop = y + 27.0;
            let gbot = lay.mute.y - 25.0;
            let gh = (gbot - gtop).max(24.0);
            draw_rectangle(cx - gw / 2.0, gtop, gw, gh, pal.gauge_bg);
            draw_rectangle(cx - gw / 2.0, gtop + gh * (1.0 - oil_frac), gw, gh * oil_frac, oil_col);
            draw_rectangle_lines(cx - gw / 2.0, gtop, gw, gh, 1.5, pal.gauge_edge);
            u.text("OIL", cx, gbot + 13.0, cap_sz.max(19.0), pal.ink_dim, Align::Center);
            u.buttons.push(("oil".to_string(), Rect::new(cx - gw / 2.0, gtop, gw, gh)));
        } else {
            // ProggyClean cap-height is ~0.44 * nominal size: nominal 28-30 px renders
            // at ~12.5-13.2 CSS px ink height on desktop/tablet, and ~20-22 px renders
            // at ~10 CSS px ink height on phone.
            let big_hud = sw >= 760.0 && sh >= 700.0;
            let mid_l = lay.pause.right() + 6.0;
            let mid_r = lay.mute.x - 6.0;
            let slot = (mid_r - mid_l) / 4.0;
            let ts = if big_hud { 32.0 } else { (22.0 * k).min(slot * 0.36).max(20.0) };
            let cap_sz = if big_hud {
                28.5
            } else {
                (20.5 * k).clamp(19.5, 23.0).min(slot * 0.32)
            };
            let val_cy = if big_hud { 24.0 } else { 19.0 * k };
            let lbl_cy = if big_hud { 52.0 } else { 42.0 * k };
            let x = |i: f32| mid_l + slot * (i + 0.5);

            u.text(&night_txt, x(0.0), val_cy, ts, pal.gold, Align::Center);
            u.text(night_cap, x(0.0), lbl_cy, cap_sz, pal.ink_dim, Align::Center);

            let hw = u.text_size(&home_txt, ts).x;
            let h_ic = (ts * 0.62).min(18.0);
            let hx0 = x(1.0) - (h_ic + 6.0 + hw) / 2.0;
            ui::icon_boat(hx0 + h_ic * 0.45, val_cy, h_ic, home_col);
            u.text(&home_txt, hx0 + h_ic + 6.0, val_cy, ts, home_col, Align::Left);
            u.text("HOME", x(1.0), lbl_cy, cap_sz, pal.ink_dim, Align::Center);

            let ww = u.text_size(&wreck_txt, ts).x;
            let w_ic = (ts * 0.54).min(16.0);
            let wx0 = x(2.0) - (w_ic + 6.0 + ww) / 2.0;
            ui::icon_wreck(wx0 + w_ic * 0.45, val_cy, w_ic, pal.red);
            u.text(&wreck_txt, wx0 + w_ic + 6.0, val_cy, ts, wcol, Align::Left);
            u.text("WRECKS", x(2.0), lbl_cy, cap_sz, pal.ink_dim, Align::Center);

            u.text(&score_txt, x(3.0), val_cy, ts, pal.ink, Align::Center);
            u.text("SCORE", x(3.0), lbl_cy, cap_sz, pal.ink_dim, Align::Center);

            // Oil gauge row: dynamically measured OIL & % labels so nothing ever overlaps.
            let oil_sz = if big_hud { 29.5 } else { (21.5 * k).clamp(20.5, 24.0) };
            let gh = if big_hud { 18.0 } else { (13.0 * k).round() };
            let gy_cy = lay.hud.h - if big_hud { 23.0 } else { 18.0 * k };
            let gy = (gy_cy - gh / 2.0).round();
            let pct_txt = format!("{:.0}%", oil_frac * 100.0);
            let oil_w = u.text_size("OIL", oil_sz).x;
            let pct_w = u.text_size("100%", oil_sz).x;
            let gx = (mid_l + oil_w + 10.0 * k).round();
            let gw = (mid_r - pct_w - 10.0 * k - gx).max(40.0).round();
            u.text("OIL", mid_l, gy_cy, oil_sz, pal.ink_dim, Align::Left);
            draw_rectangle(gx, gy, gw, gh, pal.gauge_bg);
            draw_rectangle(gx, gy, gw * oil_frac, gh, oil_col);
            draw_rectangle_lines(gx, gy, gw, gh, 1.5, pal.gauge_edge);
            u.text(&pct_txt, mid_r, gy_cy, oil_sz, pal.ink, Align::Right);
            u.buttons.push(("oil".to_string(), Rect::new(gx, gy, gw, gh)));
        }

        // Controls: big beam-mode toggle, lamp, foghorn, lens.
        let mode_lbl = match w.mode {
            BeamMode::Narrow => "FOCUS",
            BeamMode::Wide => "FLOOD",
        };
        let mode_cap = match w.mode {
            BeamMode::Narrow => "far · cheap",
            BeamMode::Wide => "wide · costly",
        };
        if Self::toggle_button(u, "mode", lay.mode, mode_lbl, mode_cap, w.mode == BeamMode::Wide, true) && playing {
            *action = Some(ACT_MODE);
        }
        let lamp_lbl = if w.oil <= 0.0 { "EMPTY" } else if w.lamp_on { "LAMP" } else { "OFF" };
        if Self::toggle_button(u, "lamp", lay.lamp, lamp_lbl, "on/off", w.beam_on(), false) && playing {
            *action = Some(ACT_LAMP);
        }
        if w.stats.has_horn() {
            let lbl = if w.horn_ready() { "HORN".to_string() } else { format!("{:.0}s", w.horn_cd.ceil()) };
            if Self::toggle_button(u, "horn", lay.horn, &lbl, "slow", w.horn_t > 0.0, false) && playing {
                *action = Some(ACT_HORN);
            }
        }
        if w.stats.has_lens() && Self::toggle_button(u, "lens", lay.lens, "LENS", "park", w.lens_angle.is_some(), false) && playing {
            *action = Some(ACT_LENS);
        }
    }

    /// A control button with a big label and a legible caption; `on` lights it up.
    fn toggle_button(u: &mut Ui, id: &str, r: Rect, label: &str, caption: &str, on: bool, big: bool) -> bool {
        let clicked = u.button_frame(id, r);
        let pal = u.pal();
        if on {
            draw_rectangle(r.x + 3.0, r.y + 3.0, r.w - 6.0, r.h - 6.0, pal.btn_on);
        }
        let ls = if big { (r.h * 0.38).min(38.0) } else { (r.h * 0.34).min(32.0) };
        let ls = ls.min((r.w - 10.0) / (u.text_size(label, 10.0).x / 10.0).max(0.5));
        u.text(label, r.x + r.w / 2.0, r.y + r.h * 0.35, ls, if on { pal.gold } else { pal.ink }, Align::Center);
        let cs = (r.h * 0.32)
            .clamp(19.5, 30.0)
            .min((r.w - 8.0) / (u.text_size(caption, 10.0).x / 10.0).max(0.5));
        u.text(caption, r.x + r.w / 2.0, r.y + r.h * 0.74, cs, pal.ink_dim, Align::Center);
        clicked
    }

    fn draw_pause(&mut self, p: &Play, field: Rect, k: f32, action: &mut Option<i32>) {
        let muted = self.audio.muted;
        let u = &mut self.ui;
        let pal = u.pal();
        draw_rectangle(field.x, field.y, field.w, field.h, pal.scrim);
        let pw = (field.w - 32.0).min(300.0 * k);
        let mut bh = 50.0 * k;
        let mut gap = 10.0 * k;
        if 60.0 * k + 4.0 * (bh + gap) + gap > field.h - 12.0 {
            bh = 44.0;
            gap = 6.0;
        }
        let ph = 60.0 * k + 4.0 * (bh + gap) + gap;
        let r = Rect::new(field.center().x - pw / 2.0, field.y + (field.h - ph) / 2.0, pw, ph);
        u.panel(r);
        u.text_shadow("Paused", r.x + pw / 2.0, r.y + 32.0 * k, 24.0 * k, pal.gold, Align::Center);
        let bx = r.x + 16.0 * k;
        let bw = pw - 32.0 * k;
        let mut y = r.y + 60.0 * k;
        let retry = if matches!(p.mode, Mode::Daily { .. }) { "Retry" } else { "Restart run" };
        for (id, label, act) in [
            ("Resume", "Resume", ACT_RESUME),
            ("Retry", retry, ACT_RETRY),
            ("Title", "Title screen", ACT_TITLE),
            ("sound", if muted { "Sound: off" } else { "Sound: on" }, ACT_MUTE),
        ] {
            if u.button(id, Rect::new(bx, y, bw, bh), label) {
                *action = Some(act);
            }
            y += bh + gap;
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
            *action = Some(ACT_RESUME);
        }
    }

    fn draw_upgrade(&mut self, p: &Play, field: Rect, k: f32) -> Option<usize> {
        let u = &mut self.ui;
        let pal = u.pal();
        let w = &p.world;
        draw_rectangle(field.x, field.y, field.w, field.h, pal.scrim);
        let wide = field.w > field.h * 1.3;
        let pw = (field.w - 20.0).min(if wide { 660.0 * k } else { 390.0 * k });
        let n = p.offers.len().max(1) as f32;
        let card_h = if wide { (field.h - 150.0 * k).clamp(80.0, 130.0 * k) } else { (66.0 * k).max(58.0) };
        let gap = 10.0 * k;
        let ph = if wide { 100.0 * k + card_h + 20.0 * k } else { 100.0 * k + n * (card_h + gap) + 10.0 * k };
        let ph = ph.min(field.h - 8.0);
        let r = Rect::new(field.center().x - pw / 2.0, field.y + (field.h - ph) / 2.0, pw, ph);
        u.panel(r);
        let cx = r.center().x;
        let head = format!("Night {} safe!", w.night.number);
        u.text_shadow(&head, cx, r.y + 26.0 * k, 24.0 * k, pal.gold, Align::Center);
        let line = format!("{} home · {} wrecks · {} pts", w.home, w.wrecks, p.total_score());
        let ls = (15.0 * k).min((pw - 20.0) / (u.text_size(&line, 10.0).x / 10.0));
        u.text(&line, cx, r.y + 52.0 * k, ls, pal.ink, Align::Center);
        u.text("Pick a keeper upgrade", cx, r.y + 76.0 * k, 15.0 * k, pal.ink_dim, Align::Center);
        let mut pick = None;
        let top = r.y + 92.0 * k;
        for (i, up) in p.offers.iter().enumerate() {
            let cr = if wide {
                let cw = (pw - 32.0 * k - gap * (n - 1.0)) / n;
                Rect::new(r.x + 16.0 * k + i as f32 * (cw + gap), top, cw, card_h)
            } else {
                Rect::new(r.x + 14.0 * k, top + i as f32 * (card_h + gap), pw - 28.0 * k, card_h)
            };
            if u.button_frame(&format!("up{i}"), cr) {
                pick = Some(i);
            }
            let ts = (17.0 * k).min((cr.w - 12.0) / (u.text_size(up.title(), 10.0).x / 10.0));
            let ds = (14.5 * k).min((cr.w - 12.0) / (u.text_size(up.desc(), 10.0).x / 10.0)).max(11.0);
            u.text(up.title(), cr.center().x, cr.y + cr.h * 0.36, ts, pal.gold, Align::Center);
            u.text(up.desc(), cr.center().x, cr.y + cr.h * 0.68, ds, pal.ink, Align::Center);
            if is_key_pressed([KeyCode::Key1, KeyCode::Key2, KeyCode::Key3][i.min(2)]) {
                pick = Some(i);
            }
        }
        pick
    }

    fn draw_result(&mut self, p: &Play, field: Rect, k: f32, action: &mut Option<i32>) {
        let best = self.best;
        let daily_best = self.daily_best.clone();
        let u = &mut self.ui;
        let pal = u.pal();
        let light_mode = u.light_mode;
        let w = &p.world;
        draw_rectangle(field.x, field.y, field.w, field.h, pal.scrim);
        let pw = (field.w - 24.0).min(390.0 * k);
        let ph = (244.0 * k).min(field.h - 12.0);
        let r = Rect::new(field.center().x - pw / 2.0, field.y + (field.h - ph) / 2.0, pw, ph);
        u.panel(r);
        let cx = r.center().x;
        let won = w.outcome == Outcome::Won;
        let fit = |u: &Ui, s: &str, want: f32| want.min((pw - 24.0) / (u.text_size(s, 10.0).x / 10.0).max(0.5));
        let (head, hcol, l1, l2) = match &p.mode {
            Mode::Daily { date, .. } => {
                let head = if won { "Daily Storm safe!" } else { "Lost in the storm" };
                let l1 = format!("Daily Storm · {date} · {}", daily::format_time(w.time));
                let l2 = daily::result_summary(w.home, w.night.goal, p.new_best, daily_best.as_ref());
                (head.to_string(), if won { pal.gold } else { pal.red }, l1, l2)
            }
            Mode::Run => {
                let nights_won = p.night_results.iter().filter(|&&x| x).count();
                let head = if p.victory { "Every night kept!".to_string() } else { format!("Run over · night {}", w.night.number) };
                let why = match w.lose_reason {
                    Some(LoseReason::Dawn) => "Dawn came before enough boats were home",
                    Some(LoseReason::Wrecks) => "Too many boats on the rocks",
                    None => "The archipelago sleeps safe tonight",
                };
                let l1 = format!("{nights_won}/{RUN_NIGHTS} nights · {} pts{}", p.total_score(), if p.new_best { " · new best" } else { "" });
                let l2 = match (p.new_best, best) {
                    (false, Some(b)) => format!("{why} · best {}", b.score),
                    _ => why.to_string(),
                };
                (head, if p.victory { pal.gold } else { pal.red }, l1, l2)
            }
        };
        u.text_shadow(&head, cx, r.y + ph * 0.13, fit(u, &head, 24.0 * k), hcol, Align::Center);
        if matches!(p.mode, Mode::Daily { .. }) {
            ui::stars_row(cx, r.y + ph * 0.3, (13.0 * k).min(ph * 0.06), w.stars(), light_mode);
        } else {
            // One moon per night: gold = kept, red = lost, grey = not reached.
            let step = 26.0 * k;
            let won_dot = if light_mode { Color::new(0.84, 0.52, 0.03, 1.0) } else { GOLD };
            let off_dot = if light_mode { Color::new(0.72, 0.78, 0.86, 1.0) } else { Color::new(0.25, 0.28, 0.35, 1.0) };
            for i in 0..RUN_NIGHTS {
                let x = cx + (i as f32 - 2.0) * step;
                let c = match p.night_results.get(i) {
                    Some(true) => won_dot,
                    Some(false) => pal.red,
                    None => off_dot,
                };
                draw_circle(x, r.y + ph * 0.3, 8.0 * k, c);
            }
        }
        u.text(&l1, cx, r.y + ph * 0.46, fit(u, &l1, 16.0 * k), pal.ink, Align::Center);
        u.text(&l2, cx, r.y + ph * 0.58, fit(u, &l2, 14.5 * k), pal.ink_dim, Align::Center);
        let gap = 8.0 * k;
        let bh = (50.0 * k).min(ph * 0.24).max(44.0);
        let bw = (pw - 32.0 * k - gap * 2.0) / 3.0;
        let by = r.bottom() - bh - 14.0 * k;
        let mut bx = r.x + 16.0 * k;
        if u.button_primary("Share", Rect::new(bx, by, bw, bh), "Share") {
            *action = Some(ACT_SHARE);
        }
        bx += bw + gap;
        let again = if matches!(p.mode, Mode::Daily { .. }) { "Retry" } else { "Again" };
        if u.button("Retry", Rect::new(bx, by, bw, bh), again) {
            *action = Some(ACT_RETRY);
        }
        bx += bw + gap;
        if u.button("Title", Rect::new(bx, by, bw, bh), "Title") {
            *action = Some(ACT_TITLE);
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
            *action = Some(ACT_RETRY);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_world(
    r: &mut Renderer,
    world: &World,
    fx: &Effects,
    view: &View,
    time: f32,
    rings: bool,
    dim: f32,
    light_mode: bool,
    field_top_px: f32,
) {
    let light = LightParams {
        beam_angle: world.beam_angle,
        half_width: world.beam_half(),
        range: world.beam_range().max(0.01),
        glow: world.glow_radius(),
        flash: (world.flash / sim::FLASH_TIME).clamp(0.0, 1.0),
        fog: if world.fog.is_empty() { 0.0 } else { 0.12 },
        time,
        wind: world.night.current,
        dim,
        calm: 0.0,
        lens: world.lens_angle.filter(|_| world.oil > 0.0),
        light_mode,
        field_top_px,
    };
    r.frame(
        view,
        &light,
        || render::draw_world_lit(world, fx, view, time, rings, light_mode),
        || render::draw_world_dark(world, fx, view, time, rings, light_mode),
    );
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
    fn run_share_text_format() {
        let t = run_share_text(&[true, true, false], 1234, false);
        assert_eq!(t, "Pettu Lighthouse · Keeper run\n🌙🌙💥 2/5 nights · 1234 pts\nhttps://knybbe.github.io/pettu-lighthouse/");
        assert!(run_share_text(&[true; 5], 9, true).starts_with("Pettu Lighthouse · Kept the light all run"));
    }
}
