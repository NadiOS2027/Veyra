cmake_minimum_required(VERSION 3.21)

project(veyra-ui VERSION 26.12.1 LANGUAGES NONE)

include(GNUInstallDirs)

install(FILES
    Veyra/UI/qmldir
    Veyra/UI/ConnectedCard.qml
    Veyra/UI/FrameShell.qml
    Veyra/UI/SectionCard.qml
    Veyra/UI/SettingRow.qml
    Veyra/UI/StateLayer.qml
    Veyra/UI/StyledRect.qml
    Veyra/UI/Theme.qml
    Veyra/UI/Tokens.qml
    Veyra/UI/VeyraAnim.qml
    Veyra/UI/VeyraBadge.qml
    Veyra/UI/VeyraButton.qml
    Veyra/UI/VeyraColorAnim.qml
    Veyra/UI/VeyraContextMenu.qml
    Veyra/UI/VeyraIcon.qml
    Veyra/UI/VeyraIconButton.qml
    Veyra/UI/VeyraSelect.qml
    Veyra/UI/VeyraSlider.qml
    Veyra/UI/VeyraSwitch.qml
    Veyra/UI/VeyraText.qml
    Veyra/UI/VeyraTextField.qml
    DESTINATION "${CMAKE_INSTALL_LIBDIR}/qt6/qml/Veyra/UI"
)
