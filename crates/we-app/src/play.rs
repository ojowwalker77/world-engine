//! What the window adds for the player: the panel over the picture and the one gesture, asking
//! the band for something at a spot. The window hands this its keys, the pointer and the button;
//! whatever runs the band hands it the clock and the chronicle and takes the asks.

#[cfg(target_os = "macos")]
use std::ffi::c_void;
#[cfg(target_os = "macos")]
use std::ptr::NonNull;

use we_scene::people::AskSpot;
use we_scene::{Day, Scene};
use winit::keyboard::Key;
use winit::window::Window;

use crate::gesture::{self, CLICK_POINTS, Gesture};
use crate::iso;
#[cfg(target_os = "macos")]
use crate::overlay_mac::Overlay;
use crate::panel::{Panel, PanelState};
use crate::pick::View;

pub struct Play {
    /// What the panel shows. Whoever runs the band keeps the clock and chronicle here up to date.
    pub state: PanelState,
    gesture: Gesture,
    panel: Panel,
    cursor: (f64, f64),
    on_ask: Box<dyn FnMut(AskSpot)>,
    #[cfg(target_os = "macos")]
    overlay: Option<Overlay>,
}

impl Play {
    pub fn new(state: PanelState) -> Play {
        Play {
            state,
            gesture: Gesture::default(),
            panel: Panel::default(),
            cursor: (0.0, 0.0),
            on_ask: Box::new(|a| {
                eprintln!(
                    "asked to {} at {:.1} m, {:.1} m",
                    a.kind.words(),
                    a.x_dm as f32 / 10.0,
                    a.y_dm as f32 / 10.0
                )
            }),
            #[cfg(target_os = "macos")]
            overlay: None,
        }
    }

    /// Where each ask the player places goes (until the band's session takes them, they are
    /// only written to the log).
    #[allow(dead_code)]
    pub fn on_ask(&mut self, f: impl FnMut(AskSpot) + 'static) {
        self.on_ask = Box::new(f);
    }

    /// Lay the panel over the renderer's layer.
    ///
    /// # Safety
    /// `metal` must be the window's live CAMetalLayer, on the main thread.
    #[cfg(target_os = "macos")]
    pub unsafe fn attach(&mut self, metal: NonNull<c_void>) {
        self.overlay = Some(unsafe { Overlay::new(metal) });
    }

    /// A key went down. True when it was the player's (the window should leave it be).
    pub fn key(&mut self, key: &Key, window: Option<&Window>) -> bool {
        let took = self.gesture.key(key);
        if took && let Some(w) = window {
            self.show(w);
        }
        took
    }

    /// The pointer moved, in the window's pixels.
    pub fn cursor(&mut self, x: f64, y: f64, window: Option<&Window>) {
        self.cursor = (x, y);
        let slop = CLICK_POINTS * window.map_or(1.0, |w| w.scale_factor());
        self.gesture.moved(x, y, slop);
    }

    /// The left button went down or up. A click while an ask is picked places it on the land
    /// under the pointer.
    pub fn button(
        &mut self,
        pressed: bool,
        land: Option<(&Scene, &Day)>,
        open: Option<(&iso::Scene, &Window)>,
    ) {
        let (x, y) = self.cursor;
        if pressed {
            self.gesture.press(x, y);
            return;
        }
        let (Some((scene, window)), Some((sim, day))) = (open, land) else {
            return;
        };
        let slop = CLICK_POINTS * window.scale_factor();
        let Some((kind, x, y)) = self.gesture.release(x, y, slop) else {
            return;
        };
        let size = window.inner_size();
        let c = &scene.frame.camera;
        let view = View {
            target: c.target,
            heading: c.heading,
            view_height: c.view_height as f64,
            width: size.width as f64,
            height: size.height as f64,
        };
        if let Some(ask) = gesture::ask_at(sim, day, &scene.ground, &view, kind, x, y) {
            self.gesture.placed();
            self.state.standing = Some(kind);
            (self.on_ask)(ask);
            self.show(window);
        }
    }

    /// Bring the panel up to date with what it should show, drawing it again only if that
    /// changed.
    pub fn show(&mut self, window: &Window) {
        self.state.choosing = self.gesture.choosing;
        // Only macOS lays the panel over the picture so far.
        #[cfg(target_os = "macos")]
        if let Some(o) = &self.overlay {
            let size = window.inner_size();
            let scale = crate::panel::scale_for(size.height, window.scale_factor());
            if self
                .panel
                .update(&self.state, size.width, size.height, scale)
            {
                o.show(&self.panel.rgba, self.panel.width, self.panel.height);
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (window, &mut self.panel);
    }
}
