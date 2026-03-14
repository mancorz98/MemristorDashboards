#![cfg_attr(target_arch = "wasm32", allow(unused))]

use diffeq::ode::{options, Ode};
use diffeq::ode::{options::OdeOptionMap, problem::OdeProblem};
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
                Box::new(|_cc| Ok(Box::new(MinatiApp::default()))),
            )
            .await
            .expect("Failed to start eframe");
    });
}

// ── MMS memristor switching function ───────────────────────

fn fun_mms(chi: f64, w: f64, v_on: f64, v_off: f64, tau_mem: f64) -> f64 {
    let vt = 25.7e-3;
    let e1 = (-(chi - v_on) / vt).exp();
    let e2 = (-(chi + v_off) / vt).exp();
    (1.0 / tau_mem) * ((1.0 - w) / (1.0 + e1) - w * (1.0 - 1.0 / (1.0 + e2)))
}

// ── Oscillator parameters ──────────────────────────────────

#[derive(Clone)]
struct OscParams {
    a11: f64,
    a12: f64,
    a22: f64,
    a23: f64,
    a31: f64,
    a33: f64,
    b: f64,
    c: f64,
    r1: f64,
    tau1: f64,
    // memristor parameters
    r_on: f64,
    r_off: f64,
    v_on: f64,
    v_off: f64,
    tau_mem: f64,
}

impl OscParams {
    fn from_r3(r3: f64) -> Self {
        let r1 = 15e3;
        let r4 = 1e3;
        let r5 = 1e3;
        let r6 = 22e3;
        let r7 = 1e3;
        let r8 = 33e3;
        let r9 = 1e3;
        let r10 = 47e3;
        let r11 = 100e3;
        let c1 = 47e-6;
        let c2 = 22e-6;
        let _c3 = 47e-6;
        let rr = 1e3;

        let a11 = -c1 * rr / (_c3 * r8);
        let a12 = -c1 * rr / (_c3 * r7);
        let a22 = -c1 * rr / (c2 * r6);
        let a23 = -c1 * rr / (c2 * r5);
        let a31 = -rr / r9;
        let a33 = -rr / r4;
        let b = r11 / r10;
        let c = rr / r3;
        let tau1 = rr * c1;

        Self {
            a11,
            a12,
            a22,
            a23,
            a31,
            a33,
            b,
            c,
            r1,
            tau1,
            r_on: 5e3,
            r_off: 100e3,
            v_on: 0.5,
            v_off: 0.4,
            tau_mem: 1e-4,
        }
    }
}

// ── Plot mode ──────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum PlotMode {
    Attractors,
    TimeSeries,
}

// ── App state ──────────────────────────────────────────────

struct MinatiApp {
    r3: f64,
    t_end: f64,
    n_points: usize,
    // initial conditions
    y1_0: f64,
    y2_0: f64,
    y3_0: f64,
    w_0: f64,
    // plot mode
    plot_mode: PlotMode,
    // cached solution
    cached_sol: Option<CachedSolution>,
}

struct CachedSolution {
    tout: Vec<f64>,
    y1: Vec<f64>,
    y2: Vec<f64>,
    y3: Vec<f64>,
    w: Vec<f64>,
}

impl CachedSolution {
    fn get_data(&self, idx: usize) -> &[f64] {
        match idx {
            0 => &self.y1,
            1 => &self.y2,
            2 => &self.y3,
            3 => &self.w,
            _ => unreachable!(),
        }
    }
}

impl Default for MinatiApp {
    fn default() -> Self {
        Self {
            r3: 4e3,
            t_end: 100.0,
            n_points: 5000,
            y1_0: 0.2,
            y2_0: 0.0,
            y3_0: 0.0,
            w_0: 0.5,
            plot_mode: PlotMode::Attractors,
            cached_sol: None,
        }
    }
}

impl MinatiApp {
    fn simulate(&mut self) {
        let params = OscParams::from_r3(self.r3);

        let p = params.clone();
        let system = move |_t: f64, y: &Vec<f64>| -> Vec<f64> {
            let (y1, y2, y3, w) = (y[0], y[1], y[2], y[3]);

            let mem_conductance = w / p.r_on + (1.0 - w) / p.r_off;
            let u = -p.b * y2 * (1.0 + p.r1 * mem_conductance);
            let chi = -p.b * y2;

            let dy1 = p.a11 * y1 + p.a12 * y2;
            let dy2 = p.a22 * y2 + p.a23 * y3;
            let dy3 = p.a31 * y1 + p.a33 * y3 - p.c * u;
            let dw = p.tau1 * fun_mms(chi, w, p.v_on, p.v_off, p.tau_mem);

            vec![dy1, dy2, dy3, dw]
        };

        let problem = OdeProblem::builder()
            .tspan_linspace(0.0, self.t_end, self.n_points)
            .fun(system)
            .init(vec![self.y1_0, self.y2_0, self.y3_0, self.w_0])
            .build()
            .unwrap();

        let mut options = OdeOptionMap::default();
        options.insert(
            "reltol",
            options::OdeOption::Reltol(diffeq::ode::options::Reltol(1e-8)),
        );
        options.insert(
            "abstol",
            options::OdeOption::Abstol(diffeq::ode::options::Abstol(1e-8)),
        );

        let result = problem.solve(Ode::Ode45fe, options);

        match result {
            Ok(sol) => {
                let n = sol.tout.len();
                let mut tout = Vec::with_capacity(n);
                let mut y1 = Vec::with_capacity(n);
                let mut y2 = Vec::with_capacity(n);
                let mut y3 = Vec::with_capacity(n);
                let mut w = Vec::with_capacity(n);

                for (t, yv) in sol.tout.iter().zip(sol.yout.iter()) {
                    tout.push(*t);
                    y1.push(yv[0]);
                    y2.push(yv[1]);
                    y3.push(yv[2]);
                    w.push(yv[3]);
                }

                self.cached_sol = Some(CachedSolution {
                    tout,
                    y1,
                    y2,
                    y3,
                    w,
                });
            }
            Err(_) => {
                self.cached_sol = None;
            }
        }
    }
}

impl eframe::App for MinatiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // ── AGH colors ─────────────────────────────────
        let agh_bg = egui::Color32::from_rgb(247, 249, 248);
        let agh_green = egui::Color32::from_rgb(0, 105, 60);
        let agh_red = egui::Color32::from_rgb(167, 25, 48);

        let mut visuals = egui::Visuals::light();
        visuals.panel_fill = agh_bg;
        visuals.window_fill = agh_bg;
        visuals.widgets.active.bg_fill = agh_green;
        visuals.widgets.hovered.bg_fill = agh_red;
        ctx.set_visuals(visuals);

        // ── Track if any parameter changed ─────────────
        let mut changed = false;

        egui::SidePanel::left("controls")
            .min_width(220.0)
            .show(ctx, |ui| {
                ui.heading("Minati Oscillator");
                ui.separator();

                // ── Circuit parameter ──────────────────
                ui.label("R₃ (Ω)");
                changed |= ui
                    .add(
                        egui::Slider::new(&mut self.r3, 1e3..=100e3)
                            .logarithmic(true)
                            .custom_formatter(|v, _| {
                                if v >= 1e3 {
                                    format!("{:.1} kΩ", v / 1e3)
                                } else {
                                    format!("{:.0} Ω", v)
                                }
                            }),
                    )
                    .changed();

                ui.separator();
                ui.label("Simulation time (s)");
                changed |= ui
                    .add(egui::Slider::new(&mut self.t_end, 1.0..=500.0).logarithmic(true))
                    .changed();

                ui.label("Output points");
                changed |= ui
                    .add(egui::Slider::new(&mut self.n_points, 1000..=20000))
                    .changed();

                // ── Initial conditions ─────────────────
                ui.separator();
                ui.heading("Initial Conditions");

                ui.label("y₁(0)");
                changed |= ui
                    .add(egui::Slider::new(&mut self.y1_0, -2.0..=2.0).step_by(0.01))
                    .changed();

                ui.label("y₂(0)");
                changed |= ui
                    .add(egui::Slider::new(&mut self.y2_0, -2.0..=2.0).step_by(0.01))
                    .changed();

                ui.label("y₃(0)");
                changed |= ui
                    .add(egui::Slider::new(&mut self.y3_0, -2.0..=2.0).step_by(0.01))
                    .changed();

                ui.label("w(0)");
                changed |= ui
                    .add(egui::Slider::new(&mut self.w_0, 0.0..=1.0).step_by(0.01))
                    .changed();

                // ── Plot mode selector ──────────────────
                ui.separator();
                ui.heading("Plot Mode");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.plot_mode, PlotMode::Attractors, "Attractors");
                    ui.selectable_value(&mut self.plot_mode, PlotMode::TimeSeries, "Time Series");
                });

                // ── Reset ──────────────────────────────
                ui.separator();
                if ui.button("Reset defaults").clicked() {
                    *self = Self::default();
                    changed = true;
                }
            });

        // ── Simulate on first run or parameter change ──
        if self.cached_sol.is_none() || changed {
            self.simulate();
        }

        // ── Central panel ──────────────────────────
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Minati 4D Memristive Oscillator");

            match self.plot_mode {
                PlotMode::Attractors => {
                    struct SubplotCfg {
                        id: &'static str,
                        x_label: &'static str,
                        y_label: &'static str,
                        x_idx: usize,
                        y_idx: usize,
                    }

                    let subplots = [
                        SubplotCfg {
                            id: "y1_y2",
                            x_label: "y₁",
                            y_label: "y₂",
                            x_idx: 0,
                            y_idx: 1,
                        },
                        SubplotCfg {
                            id: "y1_y3",
                            x_label: "y₁",
                            y_label: "y₃",
                            x_idx: 0,
                            y_idx: 2,
                        },
                        SubplotCfg {
                            id: "y2_y3",
                            x_label: "y₂",
                            y_label: "y₃",
                            x_idx: 1,
                            y_idx: 2,
                        },
                        SubplotCfg {
                            id: "y1_w",
                            x_label: "y₁",
                            y_label: "w",
                            x_idx: 0,
                            y_idx: 3,
                        },
                    ];

                    let available = ui.available_size();
                    let plot_h = (available.y - 8.0) / 2.0;

                    for row in 0..2 {
                        ui.horizontal(|ui| {
                            let plot_w = available.x / 2.0 - 4.0;
                            for col in 0..2 {
                                let sp = &subplots[row * 2 + col];
                                let data: Vec<[f64; 2]> = match &self.cached_sol {
                                    Some(sol) => {
                                        let xs = sol.get_data(sp.x_idx);
                                        let ys = sol.get_data(sp.y_idx);
                                        xs.iter().zip(ys.iter()).map(|(&x, &y)| [x, y]).collect()
                                    }
                                    None => vec![],
                                };
                                let line = Line::new(sp.id, PlotPoints::new(data))
                                    .width(1.5)
                                    .color(agh_green);

                                Plot::new(sp.id)
                                    .x_axis_label(sp.x_label)
                                    .y_axis_label(sp.y_label)
                                    .show_axes(true)
                                    .show_grid(true)
                                    .data_aspect(1.0)
                                    .allow_boxed_zoom(true)
                                    .allow_drag(true)
                                    .allow_scroll(true)
                                    .allow_zoom(true)
                                    .width(plot_w)
                                    .height(plot_h)
                                    .show(ui, |plot_ui| {
                                        plot_ui.line(line);
                                    });
                            }
                        });
                    }
                }

                PlotMode::TimeSeries => {
                    struct TsCfg {
                        id: &'static str,
                        label: &'static str,
                        idx: usize,
                        color: egui::Color32,
                    }

                    let ts_plots = [
                        TsCfg {
                            id: "t_y1",
                            label: "y₁(t)",
                            idx: 0,
                            color: agh_green,
                        },
                        TsCfg {
                            id: "t_y2",
                            label: "y₂(t)",
                            idx: 1,
                            color: agh_red,
                        },
                        TsCfg {
                            id: "t_y3",
                            label: "y₃(t)",
                            idx: 2,
                            color: egui::Color32::from_rgb(50, 50, 180),
                        },
                        TsCfg {
                            id: "t_w",
                            label: "w(t)",
                            idx: 3,
                            color: egui::Color32::from_rgb(180, 120, 0),
                        },
                    ];

                    let available = ui.available_size();
                    let plot_h = (available.y - 16.0) / 4.0;

                    for ts in &ts_plots {
                        let data: Vec<[f64; 2]> = match &self.cached_sol {
                            Some(sol) => {
                                let ys = sol.get_data(ts.idx);
                                sol.tout
                                    .iter()
                                    .zip(ys.iter())
                                    .map(|(&t, &y)| [t, y])
                                    .collect()
                            }
                            None => vec![],
                        };
                        let line = Line::new(ts.id, PlotPoints::new(data))
                            .width(1.5)
                            .color(ts.color);

                        Plot::new(ts.id)
                            .x_axis_label("t")
                            .y_axis_label(ts.label)
                            .show_axes(true)
                            .show_grid(true)
                            .allow_boxed_zoom(true)
                            .allow_drag(true)
                            .allow_scroll(true)
                            .allow_zoom(true)
                            .height(plot_h)
                            .show(ui, |plot_ui| {
                                plot_ui.line(line);
                            });
                    }
                }
            }
        });
    }
}
