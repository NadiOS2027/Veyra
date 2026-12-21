cmake_minimum_required(VERSION 3.21)

project(veyra-apps VERSION 26.12.1 LANGUAGES C CXX)

if(NOT DEFINED VEYRA_UNIFIED_VERSION)
    if(EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/../VERSION")
        file(STRINGS "${CMAKE_CURRENT_SOURCE_DIR}/../VERSION" _veyra_ver_lines LIMIT_COUNT 1)
        string(STRIP "${_veyra_ver_lines}" VEYRA_UNIFIED_VERSION)
    else()
        set(VEYRA_UNIFIED_VERSION "${PROJECT_VERSION}")
    endif()
endif()
add_compile_definitions(VEYRA_APP_VERSION="${VEYRA_UNIFIED_VERSION}")

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)

find_package(Qt6 REQUIRED COMPONENTS Core Gui Qml Quick QuickControls2 DBus Svg Test Network)
find_package(LayerShellQt QUIET)
find_package(PolkitQt6-1 QUIET)
find_package(PkgConfig REQUIRED)
pkg_check_modules(WAYLAND_CLIENT REQUIRED IMPORTED_TARGET wayland-client)
find_program(WAYLAND_SCANNER wayland-scanner REQUIRED)

qt_standard_project_setup(REQUIRES 6.5)
qt_policy(SET QTP0004 NEW)

add_library(veyra-app-common STATIC
    common/veyra_app_bridge.hpp
    common/veyra_app_bridge.cpp
    common/app_init.hpp
    common/app_init.cpp
)
target_include_directories(veyra-app-common PUBLIC
    ${CMAKE_CURRENT_SOURCE_DIR}/common
)
target_link_libraries(veyra-app-common PUBLIC
    Qt6::Core
    Qt6::Gui
    Qt6::Qml
    Qt6::Quick
    Qt6::QuickControls2
    Qt6::DBus
    Qt6::Svg
)

# ---------------------------------------------------------------------------
# veyra-files (Milestone 6.2)
# ---------------------------------------------------------------------------
qt_add_executable(veyra-files
    apps/files/main.cpp
    apps/files/file_list_model.hpp
    apps/files/file_list_model.cpp
    apps/files/file_manager_controller.hpp
    apps/files/file_manager_controller.cpp
    apps/files/file_manager_dbus.hpp
    apps/files/file_manager_dbus.cpp
    apps/files/files_compositor_ipc.hpp
    apps/files/files_compositor_ipc.cpp
    apps/files/thumbnail_provider.hpp
    apps/files/thumbnail_provider.cpp
)
qt_add_qml_module(veyra-files
    URI Veyra.Files
    VERSION 1.0
    QML_FILES
        apps/files/qml/Main.qml
        apps/files/qml/Chooser.qml
)
target_include_directories(veyra-files PRIVATE apps/files)
target_link_libraries(veyra-files PRIVATE veyra-app-common Qt6::Network)
install(TARGETS veyra-files RUNTIME DESTINATION bin)
install(FILES apps/files/data/org.veyra.Files.desktop DESTINATION share/applications)

# ---------------------------------------------------------------------------
# veyra-viewer (Milestone 6.3)
# ---------------------------------------------------------------------------
qt_add_executable(veyra-viewer
    apps/viewer/main.cpp
    apps/viewer/image_viewer_controller.hpp
    apps/viewer/image_viewer_controller.cpp
)
qt_add_qml_module(veyra-viewer
    URI Veyra.Viewer
    VERSION 1.0
    QML_FILES
        apps/viewer/qml/Main.qml
)
target_include_directories(veyra-viewer PRIVATE apps/viewer)
target_link_libraries(veyra-viewer PRIVATE veyra-app-common)
install(TARGETS veyra-viewer RUNTIME DESTINATION bin)
install(FILES apps/viewer/data/org.veyra.Viewer.desktop DESTINATION share/applications)

# ---------------------------------------------------------------------------
# veyra-archive (Clean-room Qt6/QML Archive Manager)
# ---------------------------------------------------------------------------
qt_add_executable(veyra-archive
    apps/archive/main.cpp
    apps/archive/archive_model.hpp
    apps/archive/archive_model.cpp
    apps/archive/archive_controller.hpp
    apps/archive/archive_controller.cpp
)
qt_add_qml_module(veyra-archive
    URI Veyra.Archive
    VERSION 1.0
    QML_FILES
        apps/archive/qml/Main.qml
)
target_include_directories(veyra-archive PRIVATE apps/archive)
target_link_libraries(veyra-archive PRIVATE veyra-app-common)
install(TARGETS veyra-archive RUNTIME DESTINATION bin)
install(FILES apps/archive/data/org.veyra.Archive.desktop DESTINATION share/applications)

# ---------------------------------------------------------------------------
# nadi-play (Unified Flatpak & Linyaps App Store)
# ---------------------------------------------------------------------------
qt_add_executable(nadi-play
    apps/play/main.cpp
    apps/play/store_types.hpp
    apps/play/catalog_parsers.hpp
    apps/play/catalog_parsers.cpp
    apps/play/app_list_model.hpp
    apps/play/app_list_model.cpp
    apps/play/store_controller.hpp
    apps/play/store_controller.cpp
)
qt_add_qml_module(nadi-play
    URI Nadi.Play
    VERSION 1.0
    QML_FILES
        apps/play/qml/Main.qml
        apps/play/qml/AppIcon.qml
        apps/play/qml/AppCard.qml
        apps/play/qml/DiscoverView.qml
        apps/play/qml/CatalogGridView.qml
        apps/play/qml/AppDetailView.qml
        apps/play/qml/InstalledView.qml
        apps/play/qml/UpdatesView.qml
        apps/play/qml/TasksView.qml
        apps/play/qml/SourcesView.qml
)
target_include_directories(nadi-play PRIVATE apps/play)
target_link_libraries(nadi-play PRIVATE veyra-app-common Qt6::Network)
install(TARGETS nadi-play RUNTIME DESTINATION bin)
install(FILES apps/play/data/org.nadios.Play.desktop DESTINATION share/applications)

# ---------------------------------------------------------------------------
# veyra-capture (Clean-room MIT Screenshot, Snipaste Loupe & Annotation Utility)
# ---------------------------------------------------------------------------
set(CAPTURE_SCREENCOPY_XML "${CMAKE_CURRENT_SOURCE_DIR}/apps/capture/protocols/wlr-screencopy-unstable-v1.xml")
set(CAPTURE_SCREENCOPY_HDR "${CMAKE_CURRENT_BINARY_DIR}/wlr-screencopy-unstable-v1-client-protocol.h")
set(CAPTURE_SCREENCOPY_SRC "${CMAKE_CURRENT_BINARY_DIR}/wlr-screencopy-unstable-v1-client-protocol.c")

add_custom_command(
    OUTPUT "${CAPTURE_SCREENCOPY_HDR}"
    COMMAND "${WAYLAND_SCANNER}" client-header "${CAPTURE_SCREENCOPY_XML}" "${CAPTURE_SCREENCOPY_HDR}"
    DEPENDS "${CAPTURE_SCREENCOPY_XML}"
    COMMENT "Generating wlr-screencopy-unstable-v1 client header for veyra-capture"
)

add_custom_command(
    OUTPUT "${CAPTURE_SCREENCOPY_SRC}"
    COMMAND "${WAYLAND_SCANNER}" private-code "${CAPTURE_SCREENCOPY_XML}" "${CAPTURE_SCREENCOPY_SRC}"
    DEPENDS "${CAPTURE_SCREENCOPY_XML}"
    COMMENT "Generating wlr-screencopy-unstable-v1 private code for veyra-capture"
)

qt_add_executable(veyra-capture
    apps/capture/main.cpp
    apps/capture/wayland_screencopy.hpp
    apps/capture/wayland_screencopy.cpp
    apps/capture/compositor_ipc_client.hpp
    apps/capture/compositor_ipc_client.cpp
    apps/capture/annotation_model.hpp
    apps/capture/annotation_model.cpp
    apps/capture/capture_canvas_item.hpp
    apps/capture/capture_canvas_item.cpp
    apps/capture/capture_controller.hpp
    apps/capture/capture_controller.cpp
    "${CAPTURE_SCREENCOPY_SRC}"
    "${CAPTURE_SCREENCOPY_HDR}"
)
qt_add_qml_module(veyra-capture
    URI Veyra.Capture
    VERSION 1.0
    QML_FILES
        apps/capture/qml/Main.qml
        apps/capture/qml/MainWindow.qml
        apps/capture/qml/OverlayWindow.qml
        apps/capture/qml/PinWindow.qml
)
target_include_directories(veyra-capture PRIVATE
    apps/capture
    "${CMAKE_CURRENT_BINARY_DIR}"
)
target_link_libraries(veyra-capture PRIVATE
    veyra-app-common
    PkgConfig::WAYLAND_CLIENT
    $<$<BOOL:${LayerShellQt_FOUND}>:LayerShellQt::Interface>
)
if(LayerShellQt_FOUND)
    target_compile_definitions(veyra-capture PRIVATE VEYRA_HAVE_LAYER_SHELL_QT=1)
endif()
install(TARGETS veyra-capture RUNTIME DESTINATION bin)
install(FILES apps/capture/data/org.veyra.Capture.desktop DESTINATION share/applications)

# ---------------------------------------------------------------------------
# veyra-greeter (Nadi OS M4 Path 2)
# ---------------------------------------------------------------------------
qt_add_executable(veyra-greeter
    apps/greeter/main.cpp
    apps/greeter/greeter_controller.hpp
    apps/greeter/greeter_controller.cpp
)
qt_add_qml_module(veyra-greeter
    URI Veyra.Greeter
    VERSION 1.0
    QML_FILES
        apps/greeter/qml/Main.qml
)
target_include_directories(veyra-greeter PRIVATE apps/greeter)
target_link_libraries(veyra-greeter PRIVATE veyra-app-common)
install(TARGETS veyra-greeter RUNTIME DESTINATION bin)

# ---------------------------------------------------------------------------
# veyra-terminal (Veyra Terminal wrapper over MIT-licensed foot)
# ---------------------------------------------------------------------------
install(PROGRAMS apps/terminal/veyra-terminal DESTINATION bin)
install(FILES apps/terminal/data/org.veyra.Terminal.desktop DESTINATION share/applications)

# ---------------------------------------------------------------------------
# veyra-portal-dialog (Material 3 AppChooser & Consent/Access dialog helper)
# ---------------------------------------------------------------------------
qt_add_executable(veyra-portal-dialog
    apps/portal-dialog/main.cpp
    apps/portal-dialog/portal_dialog_controller.hpp
    apps/portal-dialog/portal_dialog_controller.cpp
)
qt_add_qml_module(veyra-portal-dialog
    URI Veyra.PortalDialog
    VERSION 1.0
    QML_FILES
        apps/portal-dialog/qml/AppChooser.qml
        apps/portal-dialog/qml/ConsentDialog.qml
)
target_include_directories(veyra-portal-dialog PRIVATE apps/portal-dialog)
target_link_libraries(veyra-portal-dialog PRIVATE veyra-app-common)
install(TARGETS veyra-portal-dialog RUNTIME DESTINATION bin)

# ---------------------------------------------------------------------------
# veyra-polkit-agent (Native Veyra UI Polkit authentication agent)
# ---------------------------------------------------------------------------
if(PolkitQt6-1_FOUND)
    qt_add_executable(veyra-polkit-agent
        apps/polkit-agent/main.cpp
        apps/polkit-agent/polkit_agent_controller.hpp
        apps/polkit-agent/polkit_agent_controller.cpp
    )
    qt_add_qml_module(veyra-polkit-agent
        URI Veyra.PolkitAgent
        VERSION 1.0
        QML_FILES
            apps/polkit-agent/qml/Main.qml
    )
    target_include_directories(veyra-polkit-agent PRIVATE apps/polkit-agent)
    target_link_libraries(veyra-polkit-agent PRIVATE
        veyra-app-common
        PolkitQt6-1::Core
        PolkitQt6-1::Agent
    )
    install(TARGETS veyra-polkit-agent RUNTIME DESTINATION bin)
endif()

# ---------------------------------------------------------------------------
# Automated Qt Test Suite
# ---------------------------------------------------------------------------
enable_testing()

add_executable(test_veyra_files
    apps/files/tests/test_veyra_files.cpp
    apps/files/file_list_model.hpp
    apps/files/file_list_model.cpp
    apps/files/file_manager_controller.hpp
    apps/files/file_manager_controller.cpp
    apps/files/file_manager_dbus.hpp
    apps/files/file_manager_dbus.cpp
    apps/files/files_compositor_ipc.hpp
    apps/files/files_compositor_ipc.cpp
    apps/files/thumbnail_provider.hpp
    apps/files/thumbnail_provider.cpp
)
target_include_directories(test_veyra_files PRIVATE apps/files)
target_link_libraries(test_veyra_files PRIVATE veyra-app-common Qt6::Network Qt6::Test)
add_test(NAME test_veyra_files COMMAND test_veyra_files)

add_executable(test_veyra_viewer
    apps/viewer/tests/test_veyra_viewer.cpp
    apps/viewer/image_viewer_controller.hpp
    apps/viewer/image_viewer_controller.cpp
)
target_include_directories(test_veyra_viewer PRIVATE apps/viewer)
target_link_libraries(test_veyra_viewer PRIVATE veyra-app-common Qt6::Test)
target_compile_definitions(test_veyra_viewer PRIVATE
    VEYRA_SERVICES_BIN_DEFAULT="${CMAKE_CURRENT_SOURCE_DIR}/../veyra-services/target/release/veyra-services"
)
add_test(NAME test_veyra_viewer COMMAND test_veyra_viewer)

add_executable(test_veyra_greeter
    apps/greeter/tests/test_veyra_greeter.cpp
    apps/greeter/greeter_controller.hpp
    apps/greeter/greeter_controller.cpp
)
target_include_directories(test_veyra_greeter PRIVATE apps/greeter)
target_link_libraries(test_veyra_greeter PRIVATE veyra-app-common Qt6::Test Qt6::Network)
add_test(NAME test_veyra_greeter COMMAND test_veyra_greeter)

add_executable(test_veyra_portal_dialog
    apps/portal-dialog/tests/test_veyra_portal_dialog.cpp
    apps/portal-dialog/portal_dialog_controller.hpp
    apps/portal-dialog/portal_dialog_controller.cpp
)
target_include_directories(test_veyra_portal_dialog PRIVATE apps/portal-dialog)
target_link_libraries(test_veyra_portal_dialog PRIVATE veyra-app-common Qt6::Test)
add_test(NAME test_veyra_portal_dialog COMMAND test_veyra_portal_dialog)

if(PolkitQt6-1_FOUND)
    add_executable(test_veyra_polkit_agent
        apps/polkit-agent/tests/test_veyra_polkit_agent.cpp
        apps/polkit-agent/polkit_agent_controller.hpp
        apps/polkit-agent/polkit_agent_controller.cpp
    )
    target_include_directories(test_veyra_polkit_agent PRIVATE apps/polkit-agent)
    target_compile_definitions(test_veyra_polkit_agent PRIVATE
        VEYRA_POLKIT_AGENT_QML="${CMAKE_CURRENT_SOURCE_DIR}/apps/polkit-agent/qml/Main.qml"
    )
    target_link_libraries(test_veyra_polkit_agent PRIVATE
        veyra-app-common
        PolkitQt6-1::Core
        PolkitQt6-1::Agent
        Qt6::Test
    )
    add_test(NAME test_veyra_polkit_agent COMMAND test_veyra_polkit_agent)
endif()

add_executable(test_veyra_capture
    apps/capture/tests/test_veyra_capture.cpp
    apps/capture/wayland_screencopy.hpp
    apps/capture/wayland_screencopy.cpp
    apps/capture/compositor_ipc_client.hpp
    apps/capture/compositor_ipc_client.cpp
    apps/capture/annotation_model.hpp
    apps/capture/annotation_model.cpp
    apps/capture/capture_canvas_item.hpp
    apps/capture/capture_canvas_item.cpp
    apps/capture/capture_controller.hpp
    apps/capture/capture_controller.cpp
    "${CAPTURE_SCREENCOPY_SRC}"
    "${CAPTURE_SCREENCOPY_HDR}"
)
target_include_directories(test_veyra_capture PRIVATE
    apps/capture
    "${CMAKE_CURRENT_BINARY_DIR}"
)
target_link_libraries(test_veyra_capture PRIVATE
    veyra-app-common
    Qt6::Test
    PkgConfig::WAYLAND_CLIENT
    $<$<BOOL:${LayerShellQt_FOUND}>:LayerShellQt::Interface>
)
if(LayerShellQt_FOUND)
    target_compile_definitions(test_veyra_capture PRIVATE VEYRA_HAVE_LAYER_SHELL_QT=1)
endif()
add_test(NAME test_veyra_capture COMMAND test_veyra_capture)

add_executable(test_veyra_archive
    apps/archive/tests/test_veyra_archive.cpp
    apps/archive/archive_model.hpp
    apps/archive/archive_model.cpp
    apps/archive/archive_controller.hpp
    apps/archive/archive_controller.cpp
)
target_include_directories(test_veyra_archive PRIVATE apps/archive)
target_link_libraries(test_veyra_archive PRIVATE veyra-app-common Qt6::Test)
add_test(NAME test_veyra_archive COMMAND test_veyra_archive)

add_executable(test_nadi_play
    apps/play/tests/test_nadi_play.cpp
    apps/play/store_types.hpp
    apps/play/catalog_parsers.hpp
    apps/play/catalog_parsers.cpp
    apps/play/app_list_model.hpp
    apps/play/app_list_model.cpp
    apps/play/store_controller.hpp
    apps/play/store_controller.cpp
)
target_include_directories(test_nadi_play PRIVATE apps/play)
target_compile_definitions(test_nadi_play PRIVATE
    VEYRA_UI_SOURCE_DIR="${CMAKE_CURRENT_SOURCE_DIR}/../veyra-ui"
    NADI_PLAY_QML_IMPORT_DIR="${CMAKE_CURRENT_SOURCE_DIR}/apps/play/qml"
    NADI_PLAY_MAIN_QML="${CMAKE_CURRENT_SOURCE_DIR}/apps/play/qml/Main.qml"
)
target_link_libraries(test_nadi_play PRIVATE veyra-app-common Qt6::Network Qt6::Test)
add_test(NAME test_nadi_play COMMAND test_nadi_play)

add_subdirectory(apps/music)

set_tests_properties(
    test_veyra_files
    test_veyra_viewer
    test_veyra_greeter
    test_veyra_portal_dialog
    test_veyra_capture
    test_veyra_archive
    test_nadi_play
    PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen"
)
if(PolkitQt6-1_FOUND)
    set_tests_properties(
        test_veyra_polkit_agent
        PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen"
    )
endif()
