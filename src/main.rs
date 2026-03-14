#![cfg_attr(target_arch = "wasm32", allow(unused))]

use eframe::egui;
use egui_plot::{Line, Plot, PlotPoints};

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    println!("Run with: trunk serve");
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;

    let web_options = eframe::WebOptions::default();

    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window()
            .expect("No window")
            .document()
            .expect("No document");

        let canvas = document
            .get_element_by_id("the_canvas_id")
            .expect("Failed to find canvas")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("Not a canvas");

        eframe::WebRunner::new()
            .start(
                canvas,
                web_options,
                Box::new(|_cc| Ok(Box::new(MemristorApp::default()))),
            )
            .await
            .expect("Failed to start eframe");
    });
}

// ── App state ──────────────────────────────────────────────

struct MemristorApp {
    r_on: f64,
    r_off: f64,
    mu_v: f64,
    d: f64,
    v_amp: f64,
    freq: f64,
    n_points: usize,
    x_min: f64,
    x_max: f64,
}

impl Default for MemristorApp {
    fn default() -> Self {
        Self {
            r_on: 100.0,
            r_off: 16_000.0,
            mu_v: 1e-14,
            d: 10.0,
            v_amp: 1.0,
            freq: 1.0,
            n_points: 1000,
            x_min: -5.0,
            x_max: 5.0,
        }
    }
}

impl MemristorApp {
    fn simulate(&self) -> Vec<[f64; 2]> {
        let d_m = self.d * 1e-9;
        let r_on = self.r_on;
        let r_off = self.r_off;
        let mu_v = self.mu_v;
        let v_amp = self.v_amp;
        let freq = self.freq;

        let system = move |t: f64, y: &Vec<f64>| -> Vec<f64> {
            let x = y[0].clamp(0.0, 1.0);
            let v = v_amp * (2.0 * std::f64::consts::PI * freq * t).sin();
            let m = r_on * x + r_off * (1.0 - x);
            let current = v / m;
            vec![mu_v * r_on / (d_m * d_m) * current]
        };

        let t0 = 0.0;
        let tf = 1.0 / self.freq;

        let problem = diffeq::ode::problem::OdeProblem::builder()
            .tspan_linspace(t0, tf, self.n_points)
            .fun(system)
            .init(vec![0.5])
            .build()
            .unwrap();

        let result = problem.solve(diffeq::ode::Ode::Ode45, Default::default());

        match result {
            Ok(sol) => sol
                .tout
                .iter()
                .zip(sol.yout.iter())
                .map(|(t, y)| {
                    let x = y[0].clamp(0.0, 1.0);
                    let v = self.v_amp * (2.0 * std::f64::consts::PI * self.freq * t).sin();
                    let m = self.r_on * x + self.r_off * (1.0 - x);
                    let current = v / m;
                    [v, current * 1e3]
                })
                .collect(),
            Err(_) => vec![],
        }
    }
}

impl eframe::App for MemristorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let agh_bg = egui::Color32::from_rgb(247, 249, 248);
        let agh_green = egui::Color32::from_rgb(0, 105, 60);
        let agh_red = egui::Color32::from_rgb(167, 25, 48);

        let mut visuals = egui::Visuals::light();
        visuals.panel_fill = agh_bg;
        visuals.window_fill = agh_bg;
        visuals.widgets.active.bg_fill = agh_green;
        visuals.widgets.hovered.bg_fill = agh_red;
        ctx.set_visuals(visuals);

        egui::SidePanel::left("controls").show(ctx, |ui| {
            ui.heading("Memristor Parameters");
            ui.separator();

            ui.label("R_on (Ω)");
            ui.add(egui::Slider::new(&mut self.r_on, 10.0..=1000.0).logarithmic(true));

            ui.label("R_off (Ω)");
            ui.add(egui::Slider::new(&mut self.r_off, 1000.0..=100_000.0).logarithmic(true));

            ui.label("μ_v (m²/Vs)");
            ui.add(
                egui::Slider::new(&mut self.mu_v, 1e-16..=1e-12)
                    .logarithmic(true)
                    .custom_formatter(|v, _| format!("{:.1e}", v)),
            );

            ui.label("Device thickness D (nm)");
            ui.add(egui::Slider::new(&mut self.d, 1.0..=50.0));

            ui.label("V amplitude (V)");
            ui.add(egui::Slider::new(&mut self.v_amp, 0.1..=5.0));

            ui.label("Frequency (Hz)");
            ui.add(egui::Slider::new(&mut self.freq, 0.1..=10.0));

            ui.separator();
            ui.label("X-axis range");
            ui.add(egui::Slider::new(&mut self.x_min, -10.0..=0.0).text("min"));
            ui.add(egui::Slider::new(&mut self.x_max, 0.0..=10.0).text("max"));

            ui.separator();
            if ui.button("Reset defaults").clicked() {
                *self = Self::default();
            }
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Memristor I-V Characteristic");

            let data = self.simulate();
            let line = Line::new("I-V curve", PlotPoints::new(data)).width(2.0);

            Plot::new("iv_plot")
                .x_axis_label("Voltage (V)")
                .y_axis_label("Current (mA)")
                .show_axes(true)
                .show_grid(true)
                .include_x(self.x_min)
                .include_x(self.x_max)
                .allow_boxed_zoom(true)
                .allow_drag(true)
                .allow_scroll(true)
                .allow_zoom(true)
                .show(ui, |plot_ui| {
                    plot_ui.line(line);
                });
        });
    }
}
