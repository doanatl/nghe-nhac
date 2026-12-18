# Vibe — trình phát nhạc local (Rust + Tauri 2)

Cần: Rust, `cargo install tauri-cli --version "^2"`. Android: Android Studio + NDK, đặt `ANDROID_HOME`, `NDK_HOME`, `JAVA_HOME`, rồi
`rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android`.

## Windows 10
    cargo tauri icon src/logo.svg     # tạo bộ icon từ logo (1 lần)
    cargo tauri dev                   # chạy thử
    cargo tauri build                 # ra file cài .exe / .msi

## Android
    cargo tauri android init
    bash setup-widget.sh              # chép widget vào project Android
    cargo tauri android dev           # chạy trên máy/emulator
    cargo tauri android build --apk

Nhạc: mp3, mp4/m4a, flac, wav, ogg, opus, aac. Không dùng mạng, không cần tài khoản.
