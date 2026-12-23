//! System tray icon integration for `--minimized` startup and quick access.

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub enum TrayAction {
    OpenMain,
    OpenSettings,
    Quit,
}

pub struct AppTray {
    _tray: TrayIcon,
    open_id: MenuId,
    settings_id: MenuId,
    quit_id: MenuId,
}

impl AppTray {
    pub fn try_create(tooltip: &str, icon_rgba: &[u8], w: u32, h: u32) -> Option<Self> {
        let icon = Icon::from_rgba(icon_rgba.to_vec(), w, h).ok()?;
        let menu = Menu::new();
        let open_item = MenuItem::new("Open ixon", true, None);
        let settings_item = MenuItem::new("Settings", true, None);
        let quit_item = MenuItem::new("Quit", true, None);
        let open_id = open_item.id().clone();
        let settings_id = settings_item.id().clone();
        let quit_id = quit_item.id().clone();
        let _ = menu.append(&open_item);
        let _ = menu.append(&settings_item);
        let _ = menu.append(&quit_item);

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(tooltip)
            .with_icon(icon)
            .build()
            .ok()?;

        Some(Self {
            _tray: tray,
            open_id,
            settings_id,
            quit_id,
        })
    }

    pub fn poll(&self) -> Option<TrayAction> {
        if let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.open_id {
                return Some(TrayAction::OpenMain);
            }
            if event.id == self.settings_id {
                return Some(TrayAction::OpenSettings);
            }
            if event.id == self.quit_id {
                return Some(TrayAction::Quit);
            }
        }
        None
    }
}
