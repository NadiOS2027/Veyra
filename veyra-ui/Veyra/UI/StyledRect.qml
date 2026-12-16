import QtQuick

Rectangle {
    id: root

    color: Theme.surfaceContainer
    radius: Tokens.radiusMedium

    Behavior on color {
        VeyraColorAnim {}
    }

    Behavior on border.color {
        VeyraColorAnim {}
    }
}
