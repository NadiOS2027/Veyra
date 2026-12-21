cmake_minimum_required(VERSION 3.21)

project(veyra-settings VERSION 26.12.1 LANGUAGES CXX)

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

find_package(Qt6 REQUIRED COMPONENTS Core Gui Qml Quick DBus Test)

qt_standard_project_setup(REQUIRES 6.5)

qt_add_executable(veyra-settings
    src/main.cpp
    src/servicesclient.cpp
    src/servicesclient.hpp
)

qt_add_qml_module(veyra-settings
    URI Veyra.Settings
    VERSION 1.0
    QML_FILES
        qml/Main.qml
        qml/pages/DisplayPage.qml
        qml/pages/InputPage.qml
        qml/pages/AppearancePage.qml
        qml/pages/DesktopPage.qml
        qml/pages/ShellPage.qml
        qml/pages/PowerPage.qml
        qml/pages/ServicesPage.qml
)

target_link_libraries(veyra-settings PRIVATE
    Qt6::Core
    Qt6::Gui
    Qt6::Qml
    Qt6::Quick
    Qt6::DBus
)

install(TARGETS veyra-settings RUNTIME DESTINATION bin)
install(FILES data/org.veyra.Settings.desktop DESTINATION share/applications)

enable_testing()

add_executable(test_settings_roundtrip
    tests/test_settings_roundtrip.cpp
    src/servicesclient.cpp
    src/servicesclient.hpp
)

target_include_directories(test_settings_roundtrip PRIVATE src)

target_link_libraries(test_settings_roundtrip PRIVATE
    Qt6::Core
    Qt6::DBus
    Qt6::Test
)

target_compile_definitions(test_settings_roundtrip PRIVATE
    VEYRA_SERVICES_BIN_DEFAULT="${CMAKE_CURRENT_SOURCE_DIR}/../veyra-services/target/release/veyra-services"
)

add_test(NAME test_settings_roundtrip COMMAND test_settings_roundtrip)
