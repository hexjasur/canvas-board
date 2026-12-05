// Entry point for the compiled binary. All real logic lives in the library
// crate (`canvas_board_lib`) so it can also be reused by mobile targets.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    canvas_board_lib::run();
}
