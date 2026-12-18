#!/bin/bash
# Chạy SAU `cargo tauri android init` (dùng Git Bash trên Windows)
D=src-tauri/gen/android/app/src/main
mkdir -p $D/java/com/vibe/player $D/res/layout $D/res/xml
cp android-widget/*.kt $D/java/com/vibe/player/
cp android-widget/widget_now_playing.xml $D/res/layout/
cp android-widget/widget_info.xml $D/res/xml/
grep -q NowPlayingWidget $D/AndroidManifest.xml || sed -i '/<\/application>/e cat android-widget/manifest-snippet.xml' $D/AndroidManifest.xml
echo "Xong. Widget 'Vibe' sẽ có trong danh sách widget của điện thoại."
