//! Keeps the screen awake while the game is up. The desktop does not see a pad's input, so
//! without this it dims and locks in the middle of a run.
//!
//! On Linux this is the Wayland idle-inhibit protocol on the game's window, so it lapses of its
//! own accord when the window is out of sight or closed.

use bevy::prelude::*;

#[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
pub fn plugin(app: &mut App) {
    #[cfg(target_os = "linux")]
    app.add_systems(Update, wayland::inhibit_idle);
}

#[cfg(target_os = "linux")]
mod wayland {
    use std::error::Error;
    use std::ffi::c_void;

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

    /// Asks once, as soon as the window has a surface. It talks to the window system, so it
    /// stays on the main thread.
    pub fn inhibit_idle(
        _main_thread: NonSendMarker,
        window: Query<&RawHandleWrapper, With<PrimaryWindow>>,
        mut asked: Local<bool>,
    ) {
        if *asked {
            return;
        }
        let Ok(handle) = window.single() else {
            return;
        };
        *asked = true;
        let (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(window)) =
            (handle.get_display_handle(), handle.get_window_handle())
        else {
            return;
        };
        // SAFETY: both pointers are the primary window's, which outlives this call.
        let result = unsafe { inhibit(display.display.as_ptr(), window.surface.as_ptr()) };
        if let Err(error) = result {
            warn!("the screen may sleep during play: {error}");
        }
    }

    /// # Safety
    /// `display` must be a live `wl_display` and `surface` a live `wl_surface` on it.
    unsafe fn inhibit(display: *mut c_void, surface: *mut c_void) -> Result<(), Box<dyn Error>> {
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
