import QtQuick

Rectangle {
    id: root

    property bool first: false
    property bool last: false
    property bool selected: false
    property bool interactive: true
    property bool dragEnabled: false
    property color normalColor: Theme.surfaceContainer
    property color selectedColor: Theme.secondaryContainer
    property color rippleColor: selected ? Theme.secondaryContainerInk : Theme.ink
    readonly property alias pressed: stateLayer.pressed
    readonly property alias hovered: stateLayer.hovered

    signal clicked
    signal doubleClicked
    signal contextMenuRequested(real mouseX, real mouseY)
    signal dragStarted(real sceneX, real sceneY)
    signal dragMoved(real sceneX, real sceneY)
    signal dragFinished(real sceneX, real sceneY)

    color: selected ? selectedColor : normalColor
    radius: 0

    topLeftRadius: interactive && stateLayer.pressed && (stateLayer.pressedButtons & Qt.LeftButton)
        ? Tokens.radiusMedium
        : (selected ? Tokens.radiusLargeIncreased : (first ? Tokens.radiusLargeIncreased : Tokens.radiusExtraSmall))
    topRightRadius: interactive && stateLayer.pressed && (stateLayer.pressedButtons & Qt.LeftButton)
        ? Tokens.radiusMedium
        : (selected ? Tokens.radiusLargeIncreased : (first ? Tokens.radiusLargeIncreased : Tokens.radiusExtraSmall))
    bottomLeftRadius: interactive && stateLayer.pressed && (stateLayer.pressedButtons & Qt.LeftButton)
        ? Tokens.radiusMedium
        : (selected ? Tokens.radiusLargeIncreased : (last ? Tokens.radiusLargeIncreased : Tokens.radiusExtraSmall))
    bottomRightRadius: interactive && stateLayer.pressed && (stateLayer.pressedButtons & Qt.LeftButton)
        ? Tokens.radiusMedium
        : (selected ? Tokens.radiusLargeIncreased : (last ? Tokens.radiusLargeIncreased : Tokens.radiusExtraSmall))

    Behavior on color {
        VeyraColorAnim {}
    }
    Behavior on topLeftRadius {
        VeyraAnim {
            duration: Tokens.animFastEffects
            easing.bezierCurve: Tokens.curveExpressiveFastEffects
        }
    }
    Behavior on topRightRadius {
        VeyraAnim {
            duration: Tokens.animFastEffects
            easing.bezierCurve: Tokens.curveExpressiveFastEffects
        }
    }
    Behavior on bottomLeftRadius {
        VeyraAnim {
            duration: Tokens.animFastEffects
            easing.bezierCurve: Tokens.curveExpressiveFastEffects
        }
    }
    Behavior on bottomRightRadius {
        VeyraAnim {
            duration: Tokens.animFastEffects
            easing.bezierCurve: Tokens.curveExpressiveFastEffects
        }
    }

    StateLayer {
        id: stateLayer

        z: -1
        visible: root.interactive
        disabled: !root.interactive || !root.enabled
        dragEnabled: root.dragEnabled
        color: root.rippleColor
        topLeftRadius: root.topLeftRadius
        topRightRadius: root.topRightRadius
        bottomLeftRadius: root.bottomLeftRadius
        bottomRightRadius: root.bottomRightRadius
        onClicked: mouse => {
            if (stateLayer.consumeSuppressedClick())
                return;
            if (mouse.button === Qt.LeftButton)
                root.clicked();
        }
        onDoubleClicked: mouse => {
            if (stateLayer.isDragSuppressed)
                return;
            if (mouse.button === Qt.LeftButton)
                root.doubleClicked();
        }
        onContextMenuRequested: (mx, my) => root.contextMenuRequested(mx, my)
        onDragStarted: (sx, sy) => root.dragStarted(sx, sy)
        onDragMoved: (sx, sy) => root.dragMoved(sx, sy)
        onDragFinished: (sx, sy) => root.dragFinished(sx, sy)
    }
}
