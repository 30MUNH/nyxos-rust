#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod probe;
use anyhow::{Result, ensure};
use nyxos_rust::{engine::Engine, protocol, store, t, ui::Desktop};
use std::path::PathBuf;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let exe = protocol::executable();
    let data = std::env::var_os("NYX_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| store::default_dir().to_owned());
    ensure!(
        data.is_absolute(),
        t!(
            "NYX_DATA_DIR must be an absolute path",
            "NYX_DATA_DIR cần đường dẫn tuyệt đối"
        )
    );
    if std::env::var_os("NYX_DATA_DIR").is_some() && data.exists() {
        ensure!(
            data.join("sessions").is_dir() || data.read_dir()?.next().is_none(),
            t!(
                "Choose a NyxOS data folder or an empty folder",
                "Chọn thư mục dữ liệu NyxOS hoặc thư mục trống"
            )
        );
    }
    if args.first().is_some_and(|x| x == "--models") {
        let temp = tempfile::tempdir()?;
        println!(
            "{}",
            serde_json::to_string_pretty(&protocol::models(&exe, temp.path())?)?
        );
        return Ok(());
    }
    let screenshot = match args.as_slice() {
        [flag] if flag == "--probe" => return probe::run(),
        [] => None,
        [flag, file] if flag == "--screenshot" => Some(PathBuf::from(file)),
        [flag] if flag == "--help" => {
            println!("nyxos-rust [--models | --screenshot FILE.png | --metrics | --probe]");
            return Ok(());
        }
        [flag] if flag == "--metrics" => {
            let e = Engine::open(data, exe)?;
            println!("{}", e.export()?.display());
            return Ok(());
        }
        _ => anyhow::bail!(t!(
            "Use --help to see the options",
            "Dùng --help để xem cú pháp"
        )),
    };
    let temp = screenshot
        .as_ref()
        .map(|_| tempfile::tempdir())
        .transpose()?;
    if let Some(file) = &screenshot {
        ensure!(
            !file.exists(),
            t!("The image already exists", "Ảnh đã tồn tại")
        );
    }
    let engine = Engine::open(temp.as_ref().map_or(data, |d| d.path().to_owned()), exe)?;
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/nyxos.png"))?;
    let opts = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("NyxOS · Rust")
            .with_decorations(false)
            .with_app_id("io.nyxos.rust")
            .with_icon(icon)
            .with_inner_size([1380., 880.])
            .with_min_inner_size([830., 580.]),
        renderer: eframe::Renderer::Glow,
        depth_buffer: 24,
        // egui antialiases its own edges. Avoid four samples per pixel across
        // the entire window, including chat, the sidebar and Mini mode.
        multisampling: 0,
        ..Default::default()
    };
    eframe::run_native(
        "NyxOS Rust",
        opts,
        Box::new(move |cc| Ok(Box::new(Desktop::new(cc, engine, screenshot)?))),
    )
    .map_err(|e| anyhow::anyhow!(e.to_string()))
}
