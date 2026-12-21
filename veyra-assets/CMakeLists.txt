cmake_minimum_required(VERSION 3.21)

project(veyra-assets VERSION 26.12.1 LANGUAGES NONE)

install(FILES
    icons/hicolor/scalable/apps/veyra-logo.svg
    icons/hicolor/scalable/apps/org.nadios.Play.svg
    icons/hicolor/scalable/apps/org.veyra.Files.svg
    icons/hicolor/scalable/apps/org.veyra.Archive.svg
    icons/hicolor/scalable/apps/org.veyra.Viewer.svg
    icons/hicolor/scalable/apps/org.veyra.Capture.svg
    icons/hicolor/scalable/apps/org.veyra.Music.svg
    icons/hicolor/scalable/apps/org.veyra.Video.svg
    icons/hicolor/scalable/apps/org.veyra.Settings.svg
    icons/hicolor/scalable/apps/org.veyra.Terminal.svg
    DESTINATION share/icons/hicolor/scalable/apps
)

install(FILES
    wallpapers/veyra-prism-dark.svg
    wallpapers/veyra-prism-dark.png
    wallpapers/veyra-prism-light.svg
    wallpapers/veyra-prism-light.png
    DESTINATION share/backgrounds/veyra
)

install(FILES
    brand/veyra-mark.svg
    brand/veyra-stacked.svg
    brand/veyra-horizontal.svg
    DESTINATION share/veyra/brand
)

install(FILES
    fcitx5/themes/veyra-monet/theme.conf
    fcitx5/themes/veyra-monet/panel.svg
    fcitx5/themes/veyra-monet/highlight.svg
    fcitx5/themes/veyra-monet/prev.svg
    fcitx5/themes/veyra-monet/next.svg
    fcitx5/themes/veyra-monet/arrow.svg
    fcitx5/themes/veyra-monet/radio.svg
    DESTINATION share/fcitx5/themes/veyra-monet
)
