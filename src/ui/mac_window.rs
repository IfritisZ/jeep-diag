//! En Mac, la ventana sin barra de título aparte: el fondo de la app llega hasta arriba
//! y los tres botones quedan encima.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSTitlebarSeparatorStyle, NSWindowStyleMask, NSWindowTitleVisibility};

/// Alto de la franja de los botones. Desde ahí se arrastra la ventana, así que no lleva
/// nada que apretar.
pub const STRIP: f32 = 32.0;

/// Contesta si alcanzó a hacerlo.
pub fn blend_title_bar() -> bool {
    let Some(main_thread) = MainThreadMarker::new() else { return false };
    let windows = NSApplication::sharedApplication(main_thread).windows();
    let Some(window) = windows.iter().find(|w| w.styleMask().contains(NSWindowStyleMask::Titled)) else {
        return false;
    };
    window.setTitlebarAppearsTransparent(true);
    window.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);
    // Sigue teniendo título para el Dock y la lista de ventanas.
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    window.setStyleMask(window.styleMask() | NSWindowStyleMask::FullSizeContentView);
    true
}
