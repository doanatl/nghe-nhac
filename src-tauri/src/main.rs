// Ẩn cửa sổ console đen trên Windows ở bản Release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    myvibe_lib::run();
}
