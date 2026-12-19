mod archways;
mod arena;
mod audio;
mod camera;
mod diagnostics;
mod entities;
mod input;
mod mesh;
mod pedestals;
mod persistence;
mod player;
mod sandbox;
mod session;
mod shading;
mod shells;
mod style;
mod ui;
mod vfx;

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::{MonitorSelection, PresentMode, WindowMode};
use sim::registry::Catalog;

use crate::session::{DEFAULT_SHAPE, Demo, Session};

/// Late enough for shaders to compile; in a demo run, mid way through a recall preview.
const SCREENSHOT_AT_SECS: f32 = 2.25;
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
    /// Validate content and run the simulation headlessly, without opening a window.
    smoke_test: bool,
    /// Close the window after this many seconds; used to check startup unattended.
    exit_after: Option<f32>,
    /// Save a PNG of the rendered frame here; also closes the window.
    screenshot: Option<PathBuf>,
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
                "--exit-after" => {
                    let value = args.next().and_then(|v| v.parse().ok());
                    parsed.exit_after =
                        Some(value.ok_or("--exit-after needs a number of seconds")?);
                }
                "--screenshot" => {
                    let value = args.next().ok_or("--screenshot needs a file path")?;
                    parsed.screenshot = Some(value.into());
                }
                other => return Err(format!("unknown argument {other:?}")),
            }
        }
        Ok(parsed)
    }
}

/// Content beside the executable wins; otherwise use the source tree this binary was built from.
fn content_root() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("assets/content")))
        .filter(|dir| dir.is_dir())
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
    let mut session = if !args.demo
        && !args.sandbox
        && let Some(save) = persistence::load()
        && let Some(resumed) = Session::resume(save, &catalog)
    {
        resumed
    } else {
        // A demo always plays the same rooms, so its screenshots can be compared.
        let seed = if args.demo {
            session::FIXED_SEED
        } else {
            session::random_seed()
        };
        Session::new(shape, &catalog, seed)
    };
    if args.demo || args.sandbox {
        session.run.save_enabled = false;
        session.run.phase = session::RunPhase::Playing;
    } else {
        session.run.phase = session::RunPhase::Title { clock: 0.0 };
    }

    let mut app = App::new();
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
            resolution: (1280, 720).into(),
            present_mode: PresentMode::AutoNoVsync,
            ..default()
        }),
        ..default()
    }))
    .insert_resource(GameContent(catalog))
    .insert_resource(session)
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
    .add_plugins(pedestals::plugin);
    if args.demo {
        app.init_resource::<Demo>();
    }
    if args.sandbox {
        app.add_systems(Startup, start_in_sandbox);
    }

    let mut exit_after = args.exit_after;
    if let Some(path) = args.screenshot {
        exit_after.get_or_insert(SCREENSHOT_AT_SECS + 1.0);
        app.add_systems(
            Update,
            move |mut commands: Commands, time: Res<Time<Real>>, mut taken: Local<bool>| {
                if !*taken && time.elapsed_secs() >= SCREENSHOT_AT_SECS {
                    *taken = true;
                    commands
                        .spawn(Screenshot::primary_window())
                        .observe(save_to_disk(path.clone()));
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
