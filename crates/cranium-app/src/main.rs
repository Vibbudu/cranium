#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod favicons;
mod logger;
mod suggest;
mod ui;
mod win32_chrome;

use cranium_cef::{init_cef_and_check_subprocess, initialize_cef, pump_cef_events, shutdown_cef, CefEngine, SubprocessExit};
use cranium_core::{Rect, StorageService};
use eframe::Renderer;

use crate::app::CraniumApp;

fn run_smoke_test(storage: &StorageService) -> Result<(), String> {
    let mut cef = CefEngine::new(
        storage.data_dir().to_path_buf(),
        storage.data_dir().join("downloads"),
        true,
    );
    // Create a hidden off-screen browser or verify engine initialization + storage roundtrip
    let ws = storage.load_workspace();
    let settings = storage.load_settings();
    cef.set_ad_block_enabled(settings.ad_block_enabled);
    cef.create_tab_browser(
        "smoke-tab",
        "default",
        0,
        "about:blank",
        Rect {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        },
    );
    for _ in 0..20 {
        pump_cef_events();
        let _ = cef.poll_events();
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    cef.close_all();
    for _ in 0..10 {
        pump_cef_events();
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    println!(
        "CRA_NATIVE_SMOKE_OK spaces={} tabs={} theme={:?}",
        ws.spaces.len(),
        ws.tabs.len(),
        settings.theme
    );
    Ok(())
}

fn enable_per_monitor_v2_dpi() {
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
        let lib = LoadLibraryA(b"user32.dll\0".as_ptr());
        if !lib.is_null() {
            if let Some(sym) = GetProcAddress(lib, b"SetProcessDpiAwarenessContext\0".as_ptr()) {
                type SetDpiFn = unsafe extern "system" fn(isize) -> i32;
                let func: SetDpiFn = std::mem::transmute(sym);
                // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4
                let _ = func(-4_isize);
            }
        }
    }
}

fn main() {
    enable_per_monitor_v2_dpi();
    let cef_args = match init_cef_and_check_subprocess() {
        SubprocessExit::ExitWithCode(code) => std::process::exit(code),
        SubprocessExit::ContinueBrowserProcess(args) => args,
    };

    let storage = StorageService::open_default().expect("Failed to open Cranium storage");
    let _log_path = logger::init(storage.data_dir());
    if let Err(err) = initialize_cef(&cef_args, storage.data_dir()) {
        logger::error(&format!("CEF initialization failed: {err}"));
        eprintln!("CEF initialization failed: {err}");
        std::process::exit(1);
    }
    logger::info("CEF initialized successfully");

    let is_smoke = std::env::args().any(|a| a == "--smoke-test")
        || std::env::var("CRANIUM_SMOKE_TEST").as_deref() == Ok("1");

    if is_smoke {
        let res = run_smoke_test(&storage);
        shutdown_cef();
        if let Err(e) = res {
            logger::error(&format!("CRANIUM_SMOKE_FAIL: {e}"));
            eprintln!("CRANIUM_SMOKE_FAIL: {e}");
            std::process::exit(1);
        }
        logger::info("CRANIUM_SMOKE_OK");
        return;
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Cranium Browser")
        .with_inner_size([1380.0, 880.0])
        .with_min_inner_size([520.0, 380.0])
        .with_decorations(false)
        .with_transparent(true);
    if let Some(icon) = crate::ui::icons::cranium_app_icon_data() {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        renderer: Renderer::Wgpu,
        multisampling: 4,
        viewport,
        ..Default::default()
    };

    let _ = eframe::run_native(
        "Cranium Browser",
        native_options,
        Box::new(move |cc| Ok(Box::new(CraniumApp::new(cc, storage)))),
    );

    shutdown_cef();
}
