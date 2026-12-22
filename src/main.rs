// A release build on Windows opens no console behind the game.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod achievements;
mod altar;
mod archways;
mod arena;
mod audio;
mod camera;
mod diagnostics;
mod entities;
mod frame_cap;
mod hub;
mod input;
mod mesh;
mod online_boards;
mod pedestals;
mod persistence;
mod player;
mod profiles;
mod quips;
mod sandbox;
mod session;
mod settings;
mod shading;
mod shells;
mod style;
mod tricks;
mod ui;
mod vfx;
mod wake;
mod wardrobe;

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::window::{MonitorSelection, PresentMode, WindowMode};
use sim::registry::Catalog;

use crate::camera::PixelMode;
use crate::session::{DEFAULT_SHAPE, Demo, Session};
use crate::style::DayCycle;

/// Late enough for shaders to compile; in a demo run, mid way through a recall preview.
const SCREENSHOT_AT_SECS: f32 = 2.25;
/// How long past that to wait for the frame to arrive before giving up. A software renderer can
/// take seconds over each one.
const SCREENSHOT_PATIENCE_SECS: f32 = 60.0;
/// Long enough for the launch fade to clear before a benchmark starts counting.
const BENCH_AFTER_SECS: f32 = 4.0;
/// Simulation steps per smoke run: one minute of play.
const SMOKE_STEPS: u64 = 7_200;

#[derive(Resource)]
pub struct GameContent(pub Catalog);

#[derive(Default)]
struct Args {
    /// Open a window instead of borderless fullscreen.
    windowed: bool,
    /// Let a scripted player drive.
    demo: bool,
    /// Start in the F1 practice room.
    sandbox: bool,
    /// Start inside the Sanctum Courtyard Hub (for demo screenshots).
    hub: bool,
    /// Validate content and run the simulation headlessly, without opening a window.
    smoke_test: bool,
    /// Close the window after this many seconds; used to check startup unattended.
    exit_after: Option<f32>,
    /// Save a PNG of the rendered frame here; also closes the window.
    screenshot: Option<PathBuf>,
    /// When to take it, in seconds.
    screenshot_at: Option<f32>,
    /// Time frames for this many seconds, print their spread and close.
    bench: Option<f32>,
    // The rest choose what a demo run shows, so that any moment can be looked at.
    region: usize,
    depth: u32,
    /// The id of the room to show.
    room: Option<String>,
    /// Holds the day-night cycle at this point of it.
    hour: Option<f32>,
    /// Stay on the title screen.
    title: bool,
    /// Start with the foes gone and the doors open.
    cleared: bool,
    /// Start in Pixel Mode.
    pixel: bool,
    /// Demo in the shell style on trial.
    gunplay: bool,
    fresh_shells: bool,
    up_close: bool,
    /// Start in 8-bit mode.
    retro: bool,
    /// Open the pause menu at this page.
    menu: Option<ui::MenuPage>,
    stats_tab: Option<ui::StagedStatsTab>,
    /// Open one of the full-screen panels.
    panel: Option<ui::Panel>,
    seals_page: Option<usize>,
    seals: Option<sim::modes::SealSet>,
    /// Stand still just short of the first door or foe, or at `x,y`.
    near: Option<String>,
    /// Carry one of every shell.
    all_shells: bool,
    /// Pieces to wear, as `Head,Shoulders,Skates`. An unknown name is the original.
    outfit: Option<String>,
    /// Clear the room and stand one of every enemy, or every Warden, round the skater. With
    /// `--title` they hold still.
    lineup: Option<String>,
    /// Save this many frames in a row, a thirtieth of a second apart, numbered from the
    /// screenshot's name. Prints where the skater is in each.
    film: Option<u32>,
    /// Start on the screen shown after a defeat.
    fallen: bool,
    /// Every other shell starts perfect-caught.
    charged: bool,
    loadout: bool,
    /// Frame the whole room from above.
    overview: bool,
    size: Option<(u32, u32)>,
}

impl Args {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut parsed = Self::default();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--smoke-test" => parsed.smoke_test = true,
                "--windowed" => parsed.windowed = true,
                "--demo" => parsed.demo = true,
                "--sandbox" => parsed.sandbox = true,
                "--hub" => parsed.hub = true,
                "--exit-after" => parsed.exit_after = Some(number(&arg, args.next())?),
                "--at" => parsed.screenshot_at = Some(number(&arg, args.next())?),
                "--bench" => parsed.bench = Some(number(&arg, args.next())?),
                "--region" => parsed.region = number(&arg, args.next())?,
                "--depth" => parsed.depth = number(&arg, args.next())?,
                "--room" => parsed.room = Some(args.next().ok_or("--room needs a room id")?),
                "--hour" => parsed.hour = Some(number(&arg, args.next())?),
                "--title" => parsed.title = true,
                "--cleared" => parsed.cleared = true,
                "--gunplay" => parsed.gunplay = true,
                "--fresh-shells" => parsed.fresh_shells = true,
                "--up-close" => parsed.up_close = true,
                "--pixel" => parsed.pixel = true,
                "--retro" => parsed.retro = true,
                "--menu" => {
                    let page = args.next();
                    parsed.stats_tab = match page.as_deref() {
                        Some("stats-bests") => Some(ui::StagedStatsTab::Bests),
                        Some("stats-current") => Some(ui::StagedStatsTab::Current),
                        _ => None,
                    };
                    parsed.menu = Some(match page.as_deref() {
                        Some("main") => ui::MenuPage::Main,
                        Some("video") => ui::MenuPage::Video,
                        Some("mirror") => ui::MenuPage::Profile,
                        Some("stats" | "stats-bests" | "stats-current") => ui::MenuPage::Stats,
                        _ => {
                            return Err(
                                "--menu needs main, video, mirror, stats, stats-bests or stats-current"
                                    .into(),
                            );
                        }
                    });
                }
                "--panel" => {
                    parsed.panel = Some(match args.next().as_deref() {
                        Some("achievements") => ui::Panel::Achievements,
                        Some("leaderboard") => ui::Panel::Board,
                        Some("seals") => ui::Panel::Seals,
                        _ => return Err("--panel needs achievements, leaderboard or seals".into()),
                    });
                }
                "--seals-page" => {
                    let page = number(&arg, args.next())?;
                    if !(1..=ui::SEALS_PAGES).contains(&page) {
                        return Err(format!("--seals-page needs 1 through {}", ui::SEALS_PAGES));
                    }
                    parsed.seals_page = Some(page);
                }
                "--seals" => {
                    use sim::modes::SealSet;
                    let value = args.next().ok_or("--seals needs all or seal codes")?;
                    parsed.seals = Some(if value == "all" {
                        SealSet::ALL
                    } else if value.split('+').all(|code| SealSet::decode(code).is_some()) {
                        SealSet::from_key(&value)
                    } else {
                        return Err(format!("invalid seal selection {value:?}"));
                    });
                }
                "--loadout" => parsed.loadout = true,
                "--all-shells" => parsed.all_shells = true,
                "--charged" => parsed.charged = true,
                "--outfit" => {
                    parsed.outfit = Some(args.next().ok_or("--outfit needs three piece names")?);
                }
                "--fallen" => parsed.fallen = true,
                "--film" => parsed.film = Some(number(&arg, args.next())?),
                "--lineup" => {
                    parsed.lineup = Some(args.next().ok_or("--lineup needs enemies or wardens")?);
                }
                "--overview" => parsed.overview = true,
                "--near" => parsed.near = Some(args.next().ok_or("--near needs exit, foe or x,y")?),
                "--size" => {
                    let value = args.next().unwrap_or_default();
                    let size = value
                        .split_once('x')
                        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                    parsed.size = Some(size.ok_or("--size needs WIDTHxHEIGHT")?);
                }
                "--screenshot" => {
                    let value = args.next().ok_or("--screenshot needs a file path")?;
                    parsed.screenshot = Some(value.into());
                }
                other => return Err(format!("unknown argument {other:?}")),
            }
        }
        if parsed.seals.is_some() && !parsed.demo {
            return Err("--seals requires --demo".into());
        }
        if parsed.seals_page.is_some() && (!parsed.demo || parsed.panel != Some(ui::Panel::Seals)) {
            return Err("--seals-page requires --demo --panel seals".into());
        }
        Ok(parsed)
    }
}

/// The value of a flag that takes a number.
fn number<T: std::str::FromStr>(flag: &str, value: Option<String>) -> Result<T, String> {
    value
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("{flag} needs a number"))
}

/// Content shipped beside the executable, or in a macOS app's `Resources`, wins; otherwise use
/// the source tree this binary was built from.
fn content_root() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| {
            let beside = exe.parent()?;
            [beside.to_path_buf(), beside.join("../Resources")]
                .into_iter()
                .map(|dir| dir.join("assets/content"))
                .find(|dir| dir.is_dir())
        })
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/content"))
}

fn smoke_test(catalog: &Catalog) -> AppExit {
    let content = &catalog.content;
    let shapes = content
        .shapes
        .iter()
        .try_for_each(|shape| sim::script::smoke_run(catalog, shape, SMOKE_STEPS));
    if let Err(message) = shapes.and_then(|()| sim::script::smoke_pedestals(catalog, SMOKE_STEPS)) {
        eprintln!("smoke test failed: {message}");
        return AppExit::error();
    }
    println!(
        "smoke test passed: content valid, {} shapes and {} pedestals simulated",
        content.shapes.len(),
        content.shells.len() + content.mods.len()
    );
    AppExit::Success
}

fn start_in_sandbox(
    mut sandbox: ResMut<sandbox::Sandbox>,
    mut session: ResMut<Session>,
    content: Res<GameContent>,
) {
    sandbox.active = true;
    sandbox::load_room(&sandbox, &mut session, &content);
}

fn main() -> AppExit {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            return AppExit::error();
        }
    };
    let catalog = match Catalog::load(&content_root()) {
        Ok(catalog) => catalog,
        Err(problems) => {
            for problem in problems {
                eprintln!("content error: {problem}");
            }
            return AppExit::error();
        }
    };
    if args.smoke_test {
        return smoke_test(&catalog);
    }
    let shapes = &catalog.content.shapes;
    let Some(shape) = shapes.iter().find(|s| s.id == DEFAULT_SHAPE) else {
        eprintln!("content error: no shape called {DEFAULT_SHAPE:?}");
        return AppExit::error();
    };
    let mut session = if args.hub || (!args.demo && !args.sandbox) {
        Session::new_hub(&catalog)
            .unwrap_or_else(|| Session::new(shape, &catalog, session::random_seed()))
    } else if args.demo {
        // A demo always plays the same rooms, so its screenshots can be compared.
        Session::new(shape, &catalog, session::FIXED_SEED)
    } else {
        Session::new(shape, &catalog, session::random_seed())
    };
    if let Some(seals) = args.seals {
        session.staged_seals = true;
        session.run.selected_seals = seals;
        if !session.in_hub() {
            session.run.rules =
                sim::modes::RunRules::for_mode(sim::modes::GameMode::Endless, seals);
        }
    }
    if args.demo
        && (args.region > 0
            || args.depth > 0
            || args.room.is_some()
            || (!args.hub && args.seals.is_some()))
    {
        // The room is filled before the first frame sets the style.
        session.game.tunables.up_close = args.demo && (args.gunplay || args.up_close);
        session.jump(&catalog, args.region, args.depth, args.room.as_deref());
    }
    if args.demo && args.all_shells {
        let ids: Vec<String> = catalog
            .content
            .shells
            .iter()
            .map(|d| d.id.clone())
            .collect();
        session.game.set_clip_size(ids.len());
        for (slot, id) in ids.iter().enumerate() {
            session.game.load_shell(slot, &catalog, id);
        }
    }
    // The mirror pauses play at once, which would leave the skater up in the air.
    if args.demo && args.menu == Some(ui::MenuPage::Profile) {
        session.run.drop_in = 0.0;
    }
    if args.demo && args.charged {
        for shell in session.game.shells.iter_mut().step_by(2) {
            shell.supercharged = true;
        }
    }
    if args.demo && args.cleared {
        session.game.world.entities.retain(|e| !e.body.foe);
        session.game.world.cleared = true;
    }
    if args.demo
        && let Some(what) = &args.near
    {
        // A spot given as `x,y` is stood on as it is; a door or foe is stopped just short of.
        let spot = what
            .split_once(',')
            .and_then(|(x, y)| Some(bevy::math::Vec2::new(x.parse().ok()?, y.parse().ok()?)));
        let short_of = |target: bevy::math::Vec2| {
            let inwards = (session.game.arena.center() - target).normalize_or(bevy::math::Vec2::Y);
            target + inwards * 7.0
        };
        let stand = spot.or_else(|| {
            match what.as_str() {
                "exit" => session.run.archways.first().map(|a| a.pos),
                "foe" => session.game.world.bodies().find(|b| b.foe).map(|b| b.pos),
                _ => None,
            }
            .map(short_of)
        });
        if let Some(stand) = stand {
            let player = &mut session.game.player;
            player.pos = stand;
            player.prev_pos = stand;
        }
    }
    if args.demo
        && let Some(kind) = &args.lineup
    {
        let (all, apart) = if kind == "wardens" {
            (&catalog.content.wardens, 6.0)
        } else {
            (&catalog.content.enemies, 3.2)
        };
        session.game.world.entities.clear();
        let stand = session.game.player.pos;
        for (i, def) in all.iter().enumerate() {
            let (row, column) = (i / 4, i % 4);
            let across = column as f32 - (all.len().min(4) - 1) as f32 * 0.5;
            let at = stand + bevy::math::Vec2::new(across * apart, row as f32 * 3.4);
            session
                .game
                .spawn_entity(&catalog, &def.id, at, bevy::math::Vec2::new(0.35, 1.0));
        }
    }
    if (args.demo && !args.title) || args.sandbox {
        session.run.save_enabled = false;
        session.run.phase = session::RunPhase::Playing;
    } else {
        session.run.phase = session::RunPhase::Title { clock: 0.0 };
    }

    if args.demo {
        session.run.save_enabled = false;
        session.throwaway = true;
    }
    if args.demo && args.fallen {
        session.run.phase = session::RunPhase::Dying { timer: 0.0 };
    }

    let mut app = App::new();
    if args.demo && (args.gunplay || args.up_close) {
        app.insert_resource(player::PlaySettings {
            fresh_shells: args.fresh_shells,
            style: if args.gunplay {
                player::ShellStyle::Gunplay
            } else {
                player::ShellStyle::UpClose
            },
            ..default()
        });
    }
    if args.demo && args.pixel {
        app.insert_resource(PixelMode::on());
    }
    if args.demo && args.retro {
        app.insert_resource(PixelMode::retro());
    }
    if args.demo
        && let Some(page) = args.menu
    {
        app.insert_resource(ui::StagedMenu(page));
        if let Some(tab) = args.stats_tab {
            app.insert_resource(tab);
        }
    }
    if args.demo
        && let Some(worn) = &args.outfit
    {
        app.insert_resource(wardrobe::StagedOutfit(wardrobe::Outfit::decode(worn)));
    }
    if args.demo && args.loadout {
        app.insert_resource(ui::LoadoutOpen(false, true));
    }
    if args.demo
        && let Some(panel) = args.panel
    {
        app.insert_resource(panel);
        if let Some(page) = args.seals_page {
            ui::stage_seals_page(&mut app, page);
        }
    }
    if let Some(phase) = args.hour {
        // An endless cycle never moves on from where it starts.
        let mut day = DayCycle {
            phase: phase.rem_euclid(1.0),
            cycle_secs: f32::INFINITY,
            ..DayCycle::default()
        };
        day.evaluate();
        app.insert_resource(day);
    }
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Live Shells & Recall".into(),
            name: Some("live-shells".into()),
            mode: if args.windowed {
                WindowMode::Windowed
            } else {
                // `Primary` is unknown on Wayland, which leaves the choice to the compositor.
                WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
            },
            resolution: args.size.unwrap_or((1280, 720)).into(),
            present_mode: PresentMode::AutoNoVsync,
            ..default()
        }),
        ..default()
    }))
    .insert_resource(GameContent(catalog))
    .insert_resource(session)
    .add_plugins(profiles::plugin)
    .add_plugins((
        session::plugin,
        shading::plugin,
        style::plugin,
        input::plugin,
        arena::plugin,
        archways::plugin,
        entities::plugin,
        player::plugin,
        shells::plugin,
        vfx::plugin,
        audio::plugin,
        camera::plugin,
        ui::plugin,
        sandbox::plugin,
        diagnostics::plugin,
    ))
    .add_plugins((
        pedestals::plugin,
        altar::plugin,
        frame_cap::plugin,
        hub::plugin,
        tricks::plugin,
        online_boards::plugin,
        wake::plugin,
    ));
    if !args.demo {
        settings::remember(&mut app);
    }
    if args.demo && !args.hub && args.near.is_none() {
        app.init_resource::<Demo>();
    }
    if args.demo && args.overview {
        app.insert_resource(camera::Overview);
    }
    if args.sandbox {
        app.add_systems(Startup, start_in_sandbox);
    }

    if let Some(secs) = args.bench {
        let after = args.screenshot_at.unwrap_or(BENCH_AFTER_SECS);
        diagnostics::bench(&mut app, diagnostics::Bench { after, secs });
    }

    let mut exit_after = args.exit_after;
    let at = args.screenshot_at.unwrap_or(SCREENSHOT_AT_SECS);
    if let Some(frames) = args.film
        && let Some(path) = args.screenshot
    {
        diagnostics::film(&mut app, path, at, frames);
    } else if let Some(path) = args.screenshot {
        exit_after.get_or_insert(at + SCREENSHOT_PATIENCE_SECS);
        app.add_systems(
            Update,
            move |mut commands: Commands, time: Res<Time<Real>>, mut taken: Local<bool>| {
                if !*taken && time.elapsed_secs() >= at {
                    *taken = true;
                    commands
                        .spawn(Screenshot::primary_window())
                        .observe(save_to_disk(path.clone()))
                        .observe(
                            |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                                exit.write(AppExit::Success);
                            },
                        );
                }
            },
        );
    }
    if let Some(limit) = exit_after {
        app.add_systems(
            Update,
            move |time: Res<Time<Real>>, mut exit: MessageWriter<AppExit>| {
                if time.elapsed_secs() >= limit {
                    exit.write(AppExit::Success);
                }
            },
        );
    }
    app.run()
}
