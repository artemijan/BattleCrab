//! egui application shell.
//!
//! The window is undecorated and transparent so the frosted panels and rounded
//! corners are not framed by an opaque OS title bar — which means this file also
//! owns the title bar: dragging, minimise, and close.
//!
//! Structurally: the UI thread never blocks. All install work lives on a worker
//! thread, and every state the user can reach is reflected in [`LauncherApp::phase`].

use std::sync::mpsc;
use std::thread;

use crate::assets::Assets;
use crate::chrome::{self, Composition};
use crate::config::{self, Config};
use crate::install::{self, Cancel, InstallRequest};
use crate::launch::launch_game;
use crate::progress::{Phase, ProgressRx, Reporter};
use crate::relocate::{self, Relocation};
use crate::theme::{self, Surfaces, palette};

/// Native aspect ratio of the logo art (1408x768).
const LOGO_ASPECT: f32 = 1408.0 / 768.0;
const LOGO_WIDTH: f32 = 380.0;
const TITLE_BAR_HEIGHT: f32 = 38.0;

/// The window is a fixed size, so this is shared with the render test — which
/// asserts the layout fits inside it.
pub const WINDOW_SIZE: [f32; 2] = [900.0, 520.0];

/// Fixed height of the glass panel's contents.
///
/// The window is a fixed size and cannot scroll, so the panel must not be
/// content-sized — a long error message would push its bottom edge past the bottom
/// of the window. Every state reserves the same space instead, which also stops the
/// layout jumping as an install progresses.
const PANEL_CONTENT_HEIGHT: f32 = 234.0;

/// One line, reserved whether or not there is anything to say.
const STATUS_HEIGHT: f32 = 20.0;

/// Secondary actions (Reinstall, Cancel) are the same size as Play.
const SECONDARY_BUTTON: egui::Vec2 = theme::ACTION_BUTTON;
/// Play + gap + Reinstall, used to centre that row.
const ACTION_ROW_WIDTH: f32 = theme::ACTION_BUTTON.x * 2.0 + 10.0;

pub struct LauncherApp {
    /// What the OS does for the window (corners, blur), which decides how the
    /// backdrop is painted.
    composition: Composition,
    config: Config,
    assets: Assets,
    surfaces: Surfaces,
    /// `None` = idle. Otherwise the most recent report from the worker.
    phase: Option<Phase>,
    rx: Option<ProgressRx>,
    cancel: Cancel,
    /// The install thread, kept so a new install can wait out a cancelled one.
    worker: Option<thread::JoinHandle<()>>,
    /// Surfaced under the action button; cleared on the next successful action.
    status: Option<String>,
    /// Bottom edge of the glass panel as last laid out. Recorded so a test can
    /// assert the panel never grows past the bottom of the fixed-size window.
    panel_bottom: f32,
}

impl LauncherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut app = Self::with_context(&cc.egui_ctx);
        app.composition = chrome::apply(cc);
        app
    }

    /// Construction from a bare [`egui::Context`], so the UI can be built by the
    /// headless render harness — `CreationContext` cannot be constructed outside
    /// eframe's own startup.
    pub fn with_context(ctx: &egui::Context) -> Self {
        theme::install(ctx);
        Self {
            composition: Composition::default(),
            config: Config::load(),
            assets: Assets::load(ctx),
            surfaces: Surfaces::load(ctx),
            phase: None,
            rx: None,
            cancel: Cancel::default(),
            worker: None,
            status: None,
            panel_bottom: 0.0,
        }
    }

    fn busy(&self) -> bool {
        matches!(
            self.phase,
            Some(Phase::Connecting | Phase::Downloading { .. } | Phase::Extracting { .. })
        )
    }

    /// Stops the install. The UI shows it as stopped at once; the worker notices
    /// within a quarter-second (every wait it makes is cancellable), and anything it
    /// reports while winding down is discarded along with the channel.
    fn cancel_install(&mut self) {
        self.cancel.cancel();
        self.rx = None;
        self.phase = Some(Phase::Failed("Cancelled".into()));
        self.status = Some("Cancelled".into());
    }

    fn start_install(&mut self, ctx: &egui::Context) {
        // A cancelled worker may still be unwinding. Two workers on one install
        // folder would fight over the same files, so wait for it — briefly, since
        // it stops within a quarter-second of being cancelled.
        if let Some(previous) = self.worker.take() {
            self.cancel.cancel();
            let _ = previous.join();
        }

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.cancel = Cancel::default();
        self.phase = Some(Phase::Connecting);
        self.status = None;

        let reporter = Reporter::new(tx, Some(ctx.clone()));
        let req = InstallRequest {
            client_url: config::CLIENT_URL.to_string(),
            install_dir: self.config.install_dir.clone(),
            cancel: self.cancel.clone(),
        };
        self.worker = Some(thread::spawn(move || install::run(req, reporter)));
    }

    /// Drains everything queued since the last frame; only the final message matters
    /// because each one is a full snapshot of worker state.
    fn poll_worker(&mut self) {
        let Some(rx) = &self.rx else { return };
        let mut latest = None;
        while let Ok(phase) = rx.try_recv() {
            latest = Some(phase);
        }
        let Some(phase) = latest else { return };

        match &phase {
            Phase::Ready => {
                // The archive decides its own layout, so find l2.exe rather than
                // assuming install_dir/system/l2.exe.
                self.config.refresh_game_exe();
                self.rx = None;
                self.status = Some(self.settle_into_game_folder());
                if let Err(e) = self.config.save() {
                    tracing::warn!("could not persist config: {e:#}");
                }
            }
            Phase::Failed(msg) => {
                self.rx = None;
                self.status = Some(msg.clone());
            }
            _ => {}
        }
        self.phase = Some(phase);
    }

    fn pick_install_dir(&mut self) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("Choose install folder")
            .set_directory(&self.config.install_dir)
            .pick_folder()
        {
            self.config.install_dir = dir;
            // A new folder is a different install; re-check rather than assuming the
            // previous state carries over.
            self.config.refresh_game_exe();
            if let Err(e) = self.config.save() {
                tracing::warn!("could not persist config: {e:#}");
            }
        }
    }

    /// Moves the launcher next to the installed client and returns the status line.
    ///
    /// A failure here is cosmetic — the client is installed and playable either way —
    /// so it is reported and swallowed rather than turned into a failed install.
    fn settle_into_game_folder(&mut self) -> String {
        match relocate::relocate_self(&self.config.install_dir) {
            Ok(Relocation::AlreadyInPlace) => "Installation complete.".into(),
            Ok(Relocation::Moved(path)) => {
                tracing::info!("launcher moved to {}", path.display());
                "Installation complete. Launcher moved to the game folder.".into()
            }
            Ok(Relocation::CopiedLeftOriginal(path)) => {
                tracing::info!(
                    "launcher copied to {}, original left behind",
                    path.display()
                );
                "Installation complete. Launcher copied to the game folder — \
                 you can delete the one you downloaded."
                    .into()
            }
            Err(e) => {
                tracing::warn!("could not move launcher into the game folder: {e:#}");
                "Installation complete.".into()
            }
        }
    }

    fn play(&mut self) {
        let Some(exe) = self.config.game_exe.clone() else {
            self.status = Some("Game executable not found — try reinstalling.".into());
            return;
        };
        match launch_game(&exe, config::SERVER_IP) {
            // Nothing to say: the game window appearing is the feedback.
            Ok(()) => self.status = None,
            Err(e) => self.status = Some(format!("{e:#}")),
        }
    }
}

impl eframe::App for LauncherApp {
    /// Runs before every repaint, including repaints the worker requests while the
    /// window is hidden — so progress keeps advancing when minimised.
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    /// The window is transparent; the backdrop is painted by us, not cleared to a
    /// solid colour, so the rounded corners stay see-through.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }
}

impl LauncherApp {
    /// The whole composition. Separate from the `eframe::App` impl so the headless
    /// render test can drive it without an `eframe::Frame`.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // The whole window, not `ui.max_rect()` — that is inset by the root margin,
        // which would leave an unpainted strip along the top edge showing through to
        // the transparent background.
        let screen = ctx.viewport_rect();
        theme::paint_backdrop(ui.painter(), screen, &self.surfaces, self.composition);

        self.title_bar(ui, &ctx, screen);

        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(34, 8))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| self.logo(ui));
                ui.add_space(6.0);
                let panel =
                    theme::glass_group(ui, theme::PANEL_RADIUS, PANEL_CONTENT_HEIGHT, |ui| {
                        self.body(ui, &ctx)
                    });
                self.panel_bottom = panel.response.rect.bottom();
            });
    }

    /// Forces a state for the render test, which has no worker thread.
    #[cfg(test)]
    pub fn set_state_for_test(&mut self, phase: Option<Phase>, status: Option<String>) {
        self.phase = phase;
        self.status = status;
    }

    /// Bottom edge of the glass panel, for the overflow test.
    #[cfg(test)]
    pub fn panel_bottom(&self) -> f32 {
        self.panel_bottom
    }

    /// Pretends a client is installed, so the render test can reach the Play state.
    /// That state has an extra button and is the tallest one — it needs covering.
    #[cfg(test)]
    pub fn set_installed_for_test(&mut self, game_exe: Option<std::path::PathBuf>) {
        self.config.game_exe = game_exe;
    }

    /// Undecorated windows have no OS title bar, so this provides the drag region
    /// and the window buttons.
    fn title_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, screen: egui::Rect) {
        let bar = egui::Rect::from_min_size(
            screen.min,
            egui::Vec2::new(screen.width(), TITLE_BAR_HEIGHT),
        );
        let response = ui.interact(
            bar,
            ui.id().with("title_bar"),
            egui::Sense::click_and_drag(),
        );
        if response.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        let mut bar_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar.shrink2(egui::Vec2::new(12.0, 6.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        if window_button(&mut bar_ui, WindowGlyph::Close, palette::DANGER).clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if window_button(&mut bar_ui, WindowGlyph::Minimise, palette::TEXT_WEAK).clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
    }

    fn logo(&mut self, ui: &mut egui::Ui) {
        let size = egui::Vec2::new(LOGO_WIDTH, LOGO_WIDTH / LOGO_ASPECT);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.painter().image(
            self.assets.logo.id(),
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }

    fn body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.install_dir_row(ui);
        ui.add_space(12.0);
        self.progress_section(ui);
        ui.add_space(14.0);

        ui.vertical_centered(|ui| {
            self.action_row(ui, ctx);
            ui.add_space(6.0);
            self.status_line(ui);
        });
    }

    /// Always occupies [`STATUS_HEIGHT`], message or not.
    ///
    /// The text is truncated to a single line: failures carry a full `anyhow`
    /// context chain ("install failed: requesting https://…: connect timed out"),
    /// which wraps to several lines and would otherwise overflow the panel. The
    /// whole message stays available on hover.
    fn status_line(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let Some(status) = self.status.clone() else {
            ui.allocate_exact_size(egui::Vec2::new(width, STATUS_HEIGHT), egui::Sense::hover());
            return;
        };

        let colour = if matches!(self.phase, Some(Phase::Failed(_))) {
            palette::DANGER
        } else {
            palette::TEXT_WEAK
        };
        ui.add_sized(
            egui::Vec2::new(width, STATUS_HEIGHT),
            egui::Label::new(egui::RichText::new(&status).size(13.0).color(colour)).truncate(),
        )
        .on_hover_text(&status);
    }

    fn install_dir_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("INSTALL FOLDER")
                    .size(11.0)
                    .color(palette::TEXT_WEAK),
            );
            // Right-aligned so the button keeps its position regardless of path length.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Changing the target mid-download would strand a partial install.
                if theme::ghost_button(ui, "Change…", !self.busy()).clicked() {
                    self.pick_install_dir();
                }
            });
        });
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(self.config.install_dir.display().to_string())
                    .monospace()
                    .size(13.0),
            )
            .truncate(),
        );
    }

    fn progress_section(&mut self, ui: &mut egui::Ui) {
        let Some(phase) = &self.phase else {
            // Keep the layout from jumping when an install starts.
            ui.add_space(theme::progress_section_height());
            return;
        };

        let (caption, detail) = match phase {
            Phase::Connecting => ("Connecting".to_string(), String::new()),
            Phase::Downloading { done, total } => (
                "Downloading".to_string(),
                match total {
                    Some(t) => format!("{} / {}", human(*done), human(*t)),
                    None => human(*done),
                },
            ),
            Phase::Extracting { done, total } => (
                "Unpacking".to_string(),
                format!("{} / {}", human(*done), human(*total)),
            ),
            Phase::Ready => ("Ready to play".to_string(), String::new()),
            Phase::Failed(_) => ("Failed".to_string(), String::new()),
        };

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(caption).size(13.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(detail)
                        .size(13.0)
                        .monospace()
                        .color(palette::TEXT_WEAK),
                );
            });
        });
        ui.add_space(6.0);
        // A failed install must not animate — an indeterminate sweep reads as "still
        // working", which is the opposite of what happened. Show an empty track.
        let fraction = match phase {
            Phase::Failed(_) => Some(0.0),
            _ => phase.fraction(),
        };
        theme::glass_progress(ui, fraction);
    }

    fn action_row(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.busy() {
            if theme::ghost_button_sized(ui, "Cancel", true, SECONDARY_BUTTON).clicked() {
                self.cancel_install();
            }
            return;
        }

        if self.config.is_installed() {
            // Side by side, not stacked: `vertical_centered` would otherwise put
            // Reinstall below Play, making this state taller than every other and
            // pushing the panel past the bottom of the fixed-size window.
            let (play, reinstall) = theme::centered_row(ui, ACTION_ROW_WIDTH, |ui| {
                let play = theme::primary_button(ui, "Play").clicked();
                let reinstall =
                    theme::ghost_button_sized(ui, "Reinstall", true, SECONDARY_BUTTON).clicked();
                (play, reinstall)
            });
            if play {
                self.play();
            }
            if reinstall {
                self.start_install(ctx);
            }
        } else {
            let label = if matches!(self.phase, Some(Phase::Failed(_))) {
                "Retry"
            } else {
                "Install"
            };
            if theme::primary_button(ui, label).clicked() {
                self.start_install(ctx);
            }
        }
    }
}

/// Which icon a title-bar button shows.
#[derive(Clone, Copy)]
enum WindowGlyph {
    Close,
    Minimise,
}

/// Close and minimise are identical squares.
const WINDOW_BUTTON: egui::Vec2 = egui::Vec2::new(28.0, 28.0);
/// Both icons fill the same square, so they look the same size. Font glyphs
/// cannot: `—` is far wider than `×`.
const WINDOW_GLYPH: f32 = 10.0;

/// Small square title-bar button. Tinted on hover only, so the bar stays quiet —
/// the tint fades in and out rather than snapping.
fn window_button(
    ui: &mut egui::Ui,
    glyph: WindowGlyph,
    hover_colour: egui::Color32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(WINDOW_BUTTON, egui::Sense::click());
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
    let painter = ui.painter();
    if hover > 0.0 {
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(6),
            hover_colour.gamma_multiply(0.22 * hover),
        );
    }
    let stroke = egui::Stroke::new(1.4, palette::TEXT_WEAK.lerp_to_gamma(palette::TEXT, hover));
    let icon = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(WINDOW_GLYPH));
    match glyph {
        WindowGlyph::Close => {
            painter.line_segment([icon.left_top(), icon.right_bottom()], stroke);
            painter.line_segment([icon.right_top(), icon.left_bottom()], stroke);
        }
        WindowGlyph::Minimise => {
            painter.line_segment([icon.left_center(), icon.right_center()], stroke);
        }
    }
    response
}

/// Byte count in the units a player expects to see.
fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_readable_sizes() {
        assert_eq!(human(512), "512 B");
        assert_eq!(human(1024), "1.0 KB");
        assert_eq!(human(9_300_000_000), "8.7 GB");
    }

    #[test]
    fn fraction_is_none_when_total_unknown() {
        assert!(
            Phase::Downloading {
                done: 10,
                total: None
            }
            .fraction()
            .is_none()
        );
        assert_eq!(
            Phase::Extracting { done: 5, total: 10 }.fraction(),
            Some(0.5)
        );
    }

    /// Rasterizes the full window headlessly so the composition can actually be
    /// inspected — a theme that compiles is not a theme that looks right.
    ///
    /// Ignored by default: it needs a GPU adapter, which CI may not have. Run with
    /// `cargo test -p launcher -- --ignored render_window` and look at the PNGs in
    /// `target/ui-render/`.
    #[test]
    #[ignore = "requires a GPU adapter; run manually to inspect the UI"]
    fn render_window() {
        let out = std::path::Path::new("target/ui-render");
        std::fs::create_dir_all(out).unwrap();

        // A real file, because `is_installed` checks the path exists on disk.
        let fake_exe = out.join("l2.exe");
        std::fs::write(&fake_exe, b"MZ").unwrap();

        for (name, phase, status, installed) in states() {
            let mut app: Option<LauncherApp> = None;
            // `Cell` rather than a plain `f32`: the closure is held by the harness
            // for its whole lifetime, so a mutable capture would still be borrowed
            // when the assertion below wants to read it.
            let bottom = std::cell::Cell::new(0.0_f32);
            let mut harness = egui_kittest::Harness::builder()
                .with_size(egui::vec2(WINDOW_SIZE[0], WINDOW_SIZE[1]))
                .renderer(egui_kittest::wgpu::WgpuTestRenderer::default())
                .build_ui(|ui| {
                    let app = app.get_or_insert_with(|| LauncherApp::with_context(ui.ctx()));
                    app.set_state_for_test(phase.clone(), status.clone());
                    app.set_installed_for_test(installed.then(|| fake_exe.clone()));
                    app.draw(ui);
                    bottom.set(app.panel_bottom());
                });

            // `run()` waits for repaints to settle, which never happens while the
            // indeterminate bar is animating. A fixed number of steps is enough to
            // lay out and paint.
            harness.run_steps(3);
            let image = harness.render().expect("headless render failed");
            image.save(out.join(format!("{name}.png"))).unwrap();

            assert!(
                bottom.get() <= WINDOW_SIZE[1],
                "[{name}] panel bottom {} overflows the {}px window",
                bottom.get(),
                WINDOW_SIZE[1]
            );
        }
    }

    /// The states worth rendering. A *long* failure message is included on purpose:
    /// the panel used to be content-sized, so a full `anyhow` context chain grew it
    /// straight past the bottom of the fixed-size window. Rendering the failed state
    /// with no status message at all is what let that ship.
    #[allow(clippy::type_complexity)]
    fn states() -> Vec<(&'static str, Option<Phase>, Option<String>, bool)> {
        vec![
            ("idle", None, None, false),
            (
                "downloading",
                Some(Phase::Downloading {
                    done: 3_400_000_000,
                    total: Some(9_300_000_000),
                }),
                None,
                false,
            ),
            (
                "unpacking",
                Some(Phase::Extracting {
                    done: 7_000_000_000,
                    total: 9_300_000_000,
                }),
                None,
                false,
            ),
            (
                "failed",
                Some(Phase::Failed(LONG_ERROR.into())),
                Some(LONG_ERROR.into()),
                false,
            ),
            (
                "ready",
                Some(Phase::Ready),
                Some("Installation complete.".into()),
                true,
            ),
            // The tallest state: Play *and* Reinstall. Rendering only the
            // not-installed states is what let the panel overflow the window here.
            ("installed", None, None, true),
        ]
    }

    /// Representative of what `install()` actually produces via `{e:#}`.
    const LONG_ERROR: &str = "install failed: requesting \
        https://pub-example.r2.dev/chunks/textures.tar.zst: error sending request \
        for url: connect timed out after 30s";

    /// The logo is keyed to transparency at load; a regression here would put a
    /// black box over the backdrop.
    #[test]
    fn logo_black_is_keyed_transparent() {
        let img = crate::assets::decode_logo_for_test();
        let [w, h] = img.size;

        // Corners of the source art are solid black.
        assert_eq!(
            img.pixels[0].a(),
            0,
            "top-left pixel should be fully transparent"
        );

        // Note the centre must be indexed as row-major (`y * w + x`) — `len / 2`
        // lands on column 0 of the middle row, which is background, not artwork.
        let centre = img.pixels[(h / 2) * w + w / 2];
        assert!(
            centre.a() > 0,
            "centre of the logo should be visible, got alpha {}",
            centre.a()
        );

        // Guard against the key eating the art wholesale: a meaningful share of the
        // image must survive.
        let visible = img.pixels.iter().filter(|p| p.a() > 16).count();
        let ratio = visible as f32 / img.pixels.len() as f32;
        assert!(
            ratio > 0.10,
            "only {:.1}% of the logo survived keying",
            ratio * 100.0
        );
    }
}
