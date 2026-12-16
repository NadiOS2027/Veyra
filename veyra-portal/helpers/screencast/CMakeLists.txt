cmake_minimum_required(VERSION 3.21)

project(veyra-screencast-helper VERSION 0.1.0 LANGUAGES C)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)

include(GNUInstallDirs)
find_package(PkgConfig REQUIRED)
pkg_check_modules(PIPEWIRE REQUIRED IMPORTED_TARGET libpipewire-0.3)
pkg_check_modules(WAYLAND_CLIENT REQUIRED IMPORTED_TARGET wayland-client)
find_program(WAYLAND_SCANNER wayland-scanner REQUIRED)

set(SCREENCOPY_XML "${CMAKE_CURRENT_SOURCE_DIR}/wlr-screencopy-unstable-v1.xml")
set(SCREENCOPY_HDR "${CMAKE_CURRENT_BINARY_DIR}/wlr-screencopy-unstable-v1-client-protocol.h")
set(SCREENCOPY_SRC "${CMAKE_CURRENT_BINARY_DIR}/wlr-screencopy-unstable-v1-client-protocol.c")

add_custom_command(
    OUTPUT "${SCREENCOPY_HDR}"
    COMMAND "${WAYLAND_SCANNER}" client-header "${SCREENCOPY_XML}" "${SCREENCOPY_HDR}"
    DEPENDS "${SCREENCOPY_XML}"
    COMMENT "Generating wlr-screencopy-unstable-v1 client header"
)

add_custom_command(
    OUTPUT "${SCREENCOPY_SRC}"
    COMMAND "${WAYLAND_SCANNER}" private-code "${SCREENCOPY_XML}" "${SCREENCOPY_SRC}"
    DEPENDS "${SCREENCOPY_XML}"
    COMMENT "Generating wlr-screencopy-unstable-v1 private code"
)

add_executable(veyra-screencast-helper
    main.c
    "${SCREENCOPY_SRC}"
    "${SCREENCOPY_HDR}"
)

target_include_directories(veyra-screencast-helper PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
target_compile_options(veyra-screencast-helper PRIVATE -Wall -Wextra -Werror)
target_link_libraries(veyra-screencast-helper PRIVATE
    PkgConfig::PIPEWIRE
    PkgConfig::WAYLAND_CLIENT
    m
)

install(TARGETS veyra-screencast-helper
    RUNTIME DESTINATION "${CMAKE_INSTALL_LIBDIR}/veyra-portal"
)
