//! Keeps the screen awake while the game is up. The desktop does not see a pad's input, so
//! without this it dims and locks in the middle of a run.
//!
//! - Linux Wayland: `zwp_idle_inhibit_manager_v1` on the game's window, falling back to
//!   `gnome-session-inhibit` or `systemd-inhibit` if unavailable.
//! - Linux X11: `xdg-screensaver suspend <window_id>`, falling back to `gnome-session-inhibit`
//!   or `systemd-inhibit`.
//! - Windows: `SetThreadExecutionState` on the main thread.
//! - macOS: `caffeinate -d -i -w <pid>`, which exits on its own if the game dies.

use bevy::prelude::*;

#[allow(unused_variables)]
pub fn plugin(app: &mut App) {
    #[cfg(target_os = "linux")]
    app.add_systems(Update, linux::inhibit_idle);
    #[cfg(target_os = "windows")]
    if let Some(guard) = windows::acquire() {
        app.insert_non_send(guard);
    }
    #[cfg(target_os = "macos")]
    if let Some(guard) = macos::acquire() {
        app.insert_non_send(guard);
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use bevy::prelude::*;

    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
    }

    pub struct Guard;

    impl Drop for Guard {
        fn drop(&mut self) {
            // SAFETY: clears the per-thread execution state requested by `acquire`.
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
    }

    pub fn acquire() -> Option<Guard> {
        // SAFETY: `SetThreadExecutionState` takes plain bitflags and has no pointer arguments.
        let prev = unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED)
        };
        if prev == 0 {
            warn!("the screen may sleep during play: SetThreadExecutionState failed");
            None
        } else {
            Some(Guard)
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::process::{Child, Command, Stdio};

    use bevy::prelude::*;

    pub struct Guard(Child);

    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    pub fn acquire() -> Option<Guard> {
        match Command::new("caffeinate")
            .args(["-d", "-i", "-w", &std::process::id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => Some(Guard(child)),
            Err(error) => {
                warn!("the screen may sleep during play: {error}");
                None
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::error::Error;
    use std::ffi::c_void;
    use std::process::{Child, ChildStdin, Command, Stdio};

    use bevy::ecs::system::NonSendMarker;
    use bevy::prelude::*;
    use bevy::window::{PrimaryWindow, RawHandleWrapper};
    use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
    use wayland_client::backend::{Backend, ObjectId};
    use wayland_client::globals::{GlobalListContents, registry_queue_init};
    use wayland_client::protocol::wl_registry::{self, WlRegistry};
    use wayland_client::protocol::wl_surface::WlSurface;
    use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, delegate_noop};
    use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1;
    use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1;

    struct State;

    impl Dispatch<WlRegistry, GlobalListContents> for State {
        fn event(
            _: &mut Self,
            _: &WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    delegate_noop!(State: ZwpIdleInhibitManagerV1);
    delegate_noop!(State: ZwpIdleInhibitorV1);

    pub enum Guard {
        X11(u64),
        Child { _stdin: ChildStdin, child: Child },
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            match self {
                Self::X11(window_id) => {
                    let _ = Command::new("xdg-screensaver")
                        .args(["resume", &window_id.to_string()])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
                Self::Child { child, .. } => {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
    }

    /// Asks once, as soon as the window has a surface. It talks to the window system, so it
    /// stays on the main thread.
    pub fn inhibit_idle(
        _main_thread: NonSendMarker,
        window: Query<&RawHandleWrapper, With<PrimaryWindow>>,
        mut asked: Local<bool>,
        mut guard: Local<Option<Guard>>,
    ) {
        if *asked {
            return;
        }
        let Ok(handle) = window.single() else {
            return;
        };
        *asked = true;

        match (handle.get_display_handle(), handle.get_window_handle()) {
            (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(window)) => {
                // SAFETY: both pointers are the primary window's, which outlives this call.
                let result =
                    unsafe { inhibit_wayland(display.display.as_ptr(), window.surface.as_ptr()) };
                if let Err(error) = result {
                    *guard = inhibit_session();
                    if guard.is_none() {
                        warn!("the screen may sleep during play: {error}");
                    }
                }
            }
            (_, RawWindowHandle::Xlib(window)) => {
                *guard = inhibit_x11(window.window).or_else(inhibit_session);
            }
            (_, RawWindowHandle::Xcb(window)) => {
                *guard = inhibit_x11(u64::from(window.window.get())).or_else(inhibit_session);
            }
            _ => {
                *guard = inhibit_session();
            }
        }
    }

    fn inhibit_x11(window_id: u64) -> Option<Guard> {
        let status = Command::new("xdg-screensaver")
            .args(["suspend", &window_id.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .ok()?;
        status.success().then_some(Guard::X11(window_id))
    }

    /// Holds an idle inhibitor via `gnome-session-inhibit` or `systemd-inhibit` for as long as
    /// the piped stdin stays open (it closes cleanly on exit or crash).
    fn inhibit_session() -> Option<Guard> {
        let candidates: &[(&str, &[&str])] = &[
            (
                "gnome-session-inhibit",
                &[
                    "--inhibit",
                    "idle",
                    "--app-id",
                    "Live Shells",
                    "--reason",
                    "Playing Live Shells",
                    "cat",
                ],
            ),
            (
                "systemd-inhibit",
                &[
                    "--what=idle",
                    "--who=Live Shells",
                    "--why=Playing",
                    "--mode=block",
                    "cat",
                ],
            ),
        ];
        for &(program, args) in candidates {
            let Ok(mut child) = Command::new(program)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            else {
                continue;
            };
            if let Some(stdin) = child.stdin.take() {
                return Some(Guard::Child {
                    _stdin: stdin,
                    child,
                });
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        warn!("the screen may sleep during play: no idle inhibitor available");
        None
    }

    /// # Safety
    /// `display` must be a live `wl_display` and `surface` a live `wl_surface` on it.
    unsafe fn inhibit_wayland(
        display: *mut c_void,
        surface: *mut c_void,
    ) -> Result<(), Box<dyn Error>> {
        // SAFETY: the caller's display, which this connection borrows and never closes.
        let backend = unsafe { Backend::from_foreign_display(display.cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, queue) = registry_queue_init::<State>(&connection)?;
        let handle = queue.handle();
        let manager: ZwpIdleInhibitManagerV1 = globals.bind(&handle, 1..=1, ())?;
        // SAFETY: the caller's surface; its interface is checked.
        let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.cast()) }?;
        let surface = WlSurface::from_id(&connection, id)?;
        manager.create_inhibitor(&surface, &handle, ());
        connection.flush()?;
        // Never dropped: the inhibitor lasts as long as the game, and by the time resources
        // are torn down the display may already be gone.
        std::mem::forget((connection, queue));
        Ok(())
    }
}
