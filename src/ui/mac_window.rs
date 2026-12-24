//! On Mac, the window without a separate title bar: the app's background reaches the top and the three
//! buttons sit over it.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSTitlebarSeparatorStyle, NSWindowStyleMask, NSWindowTitleVisibility};

/// Height of the strip with the buttons. The window is dragged from there, so nothing pressable goes in it.
pub const STRIP: f32 = 32.0;

/// Returns whether it managed to do it.
pub fn blend_title_bar() -> bool {
    let Some(main_thread) = MainThreadMarker::new() else { return false };
    let windows = NSApplication::sharedApplication(main_thread).windows();
    let Some(window) = windows.iter().find(|w| w.styleMask().contains(NSWindowStyleMask::Titled)) else {
        return false;
    };
    window.setTitlebarAppearsTransparent(true);
    window.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);
    // It still has a title for the Dock and the window list.
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    window.setStyleMask(window.styleMask() | NSWindowStyleMask::FullSizeContentView);
    true
}
