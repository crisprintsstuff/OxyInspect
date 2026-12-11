use std::sync::{Arc, mpsc};

use eframe::egui;
use muda::accelerator::{Accelerator, CMD_OR_CTRL, Code};
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

pub(super) enum Action {
    Open,
    Reset,
}

/// Owns the system menu for the lifetime of the application.
pub(super) struct SystemMenu {
    menu: Menu,
    open: MenuItem,
    actions: mpsc::Receiver<Action>,
}

impl SystemMenu {
    pub(super) fn new(ctx: &egui::Context) -> muda::Result<Self> {
        let open = MenuItem::new(
            "Open files…",
            true,
            Some(Accelerator::new(CMD_OR_CTRL, Code::KeyO)),
        );
        let reset = MenuItem::new("Reset layout", true, None);
        let app = Submenu::with_items(
            "OxyInspect",
            true,
            &[
                &PredefinedMenuItem::hide(None),
                &PredefinedMenuItem::quit(None),
            ],
        )?;
        let file = Submenu::with_items("File", true, &[&open])?;
        let view = Submenu::with_items("View", true, &[&reset])?;
        let menu = Menu::with_items(&[&app, &file, &view])?;
        menu.init_for_nsapp();

        let (sender, actions) = mpsc::channel();
        let (open_id, reset_id) = (open.id().clone(), reset.id().clone());
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            let action = if event.id == open_id {
                Action::Open
            } else if event.id == reset_id {
                Action::Reset
            } else {
                return;
            };
            if sender.send(action).is_ok() {
                ctx.request_repaint();
            }
        })));
        Ok(Self {
            menu,
            open,
            actions,
        })
    }

    pub(super) fn poll(&self, open_enabled: bool) -> Option<Action> {
        if self.open.is_enabled() != open_enabled {
            self.open.set_enabled(open_enabled);
        }
        self.actions.try_recv().ok()
    }
}

impl Drop for SystemMenu {
    fn drop(&mut self) {
        MenuEvent::set_event_handler(None);
        self.menu.remove_for_nsapp();
    }
}
