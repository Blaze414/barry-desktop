mod driver;
mod events;
mod jobs;
mod parse;
mod runner;
mod theme;
mod ui;
mod worker;

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Barry")
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
            .with_inner_size([980.0, 700.0])
            .with_min_inner_size([840.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native("Barry", opts, Box::new(|cc| Ok(Box::new(ui::App::new(cc)))))
}
