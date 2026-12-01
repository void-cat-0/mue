#[path = "lib.rs"]
mod playground;

use playground::run;

fn main() {
    macroquad::Window::from_config(
        macroquad::window::Conf {
            window_title: "mue - playground".into(),
            window_width: 1100,
            window_height: 640,
            high_dpi: true,
            // The benchmark measures CPU time per frame: do not wait for vsync.
            platform: macroquad::miniquad::conf::Platform {
                swap_interval: std::env::var_os("MUE_BENCH").map(|_| 0),
                ..Default::default()
            },
            ..Default::default()
        },
        run(),
    );
}
