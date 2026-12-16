find_package(Qt6 REQUIRED COMPONENTS Concurrent Multimedia)

set(VEYRA_MUSIC_SOURCES
    src/audiolevels.h
    src/artworkurl.h
    src/backend.cpp
    src/backend.h
    src/collectionview.h
    src/desktoptheme.cpp
    src/desktoptheme.h
    src/freedmemory.h
    src/i18n.cpp
    src/i18n.h
    src/librarydata.h
    src/localcatalog.cpp
    src/localcatalog.h
    src/lrc.h
    src/m3color.cpp
    src/m3color.h
    src/m3motion.cpp
    src/m3motion.h
    src/m3shape.cpp
    src/m3shape.h
    src/main.cpp
    src/motionartwork.cpp
    src/motionartwork.h
    src/motionbackdrop.cpp
    src/motionbackdrop.h
    src/mpris.cpp
    src/mpris.h
    src/playbacknotifier.cpp
    src/playbacknotifier.h
    src/presentationfeatures.cpp
    src/productfeatures.cpp
    src/roundedart.cpp
    src/roundedart.h
    src/rowselection.h
    src/scrimcontrast.h
    src/softimage.h
    src/windowresources.h
)

file(GLOB VEYRA_MUSIC_QML_FILES
    CONFIGURE_DEPENDS
    RELATIVE "${CMAKE_CURRENT_SOURCE_DIR}"
    "${CMAKE_CURRENT_SOURCE_DIR}/qml/*.qml"
)

file(GLOB VEYRA_MUSIC_ICON_FILES
    CONFIGURE_DEPENDS
    RELATIVE "${CMAKE_CURRENT_SOURCE_DIR}"
    "${CMAKE_CURRENT_SOURCE_DIR}/assets/icons/*.svg"
)

set_source_files_properties(qml/Theme.qml PROPERTIES
    QT_QML_SINGLETON_TYPE TRUE
)

qt_add_executable(veyra-music
    ${VEYRA_MUSIC_SOURCES}
)

qt_add_qml_module(veyra-music
    URI VeyraMusicUi
    VERSION 1.0
    NO_PLUGIN
    NO_RESOURCE_TARGET_PATH
    RESOURCE_PREFIX "/"
    QML_FILES ${VEYRA_MUSIC_QML_FILES}
)

qt_add_resources(veyra-music "veyra_music_icons"
    PREFIX "/"
    BASE "."
    FILES ${VEYRA_MUSIC_ICON_FILES}
)

target_include_directories(veyra-music PRIVATE
    ${CMAKE_CURRENT_SOURCE_DIR}/src
)

target_link_libraries(veyra-music PRIVATE
    veyra-app-common
    Qt6::Concurrent
    Qt6::Multimedia
)

install(TARGETS veyra-music RUNTIME DESTINATION bin)
install(FILES data/org.veyra.Music.desktop DESTINATION share/applications)
install(FILES LICENSE NOTICE licenses/MaterialSymbols-LICENSE.txt
        DESTINATION share/licenses/veyra-music)

add_executable(test_veyra_music
    tests/test_veyra_music.cpp
    src/backend.cpp
    src/backend.h
    src/collectionview.h
    src/desktoptheme.cpp
    src/desktoptheme.h
    src/i18n.cpp
    src/i18n.h
    src/localcatalog.cpp
    src/localcatalog.h
    src/m3color.cpp
    src/m3motion.cpp
    src/m3shape.cpp
    src/motionartwork.cpp
    src/motionartwork.h
    src/motionbackdrop.cpp
    src/motionbackdrop.h
    src/mpris.cpp
    src/mpris.h
    src/playbacknotifier.cpp
    src/playbacknotifier.h
    src/presentationfeatures.cpp
    src/productfeatures.cpp
    src/roundedart.cpp
    src/roundedart.h
    src/rowselection.h
)
target_include_directories(test_veyra_music PRIVATE
    ${CMAKE_CURRENT_SOURCE_DIR}/src
)
target_link_libraries(test_veyra_music PRIVATE
    veyra-app-common
    Qt6::Concurrent
    Qt6::Multimedia
    Qt6::Test
)
add_test(NAME test_veyra_music COMMAND test_veyra_music)
set_tests_properties(test_veyra_music PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen"
)
