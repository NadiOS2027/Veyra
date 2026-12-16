import QtQuick
import QtQuick.Shapes

MouseArea {
    id: root

    property color color: Theme.ink
    property real radius: 0
    property real topLeftRadius: radius
    property real topRightRadius: radius
    property real bottomLeftRadius: radius
    property real bottomRightRadius: radius
    property bool disabled: false
    property bool dragEnabled: false
    property int dragThreshold: 8
    property alias hovered: root.containsMouse

    property bool _dragActive: false
    property bool _suppressNextClick: false
    property real _dragStartX: 0
    property real _dragStartY: 0
    property real _lastSceneX: 0
    property real _lastSceneY: 0
    readonly property bool isDragSuppressed: _dragActive || _suppressNextClick

    property real pressX: width / 2
    property real pressY: height / 2
    property real circleRadius: 0
    property real endRadiusAtPress: 0

    signal contextMenuRequested(real mouseX, real mouseY)
    signal dragStarted(real sceneX, real sceneY)
    signal dragMoved(real sceneX, real sceneY)
    signal dragFinished(real sceneX, real sceneY)

    function consumeSuppressedClick(): bool {
        if (!_suppressNextClick)
            return false;
        _suppressNextClick = false;
        return true;
    }

    readonly property real endRadius: {
        const dx = Math.max(pressX, Math.max(0, width - pressX));
        const dy = Math.max(pressY, Math.max(0, height - pressY));
        return Math.max(12, Math.hypot(dx, dy) * 1.15);
    }

    function clampRadius(r: real): real {
        return Math.max(0, Math.min(r, width / 2, height / 2));
    }

    function triggerPress(px: real, py: real): void {
        if (disabled)
            return;
        pressX = px;
        pressY = py;
        rippleFade.stop();
        circleRadius = 0;
        endRadiusAtPress = endRadius;
        rippleShape.opacity = 0.22;
        rippleAnim.restart();
    }

    anchors.fill: parent
    enabled: !disabled
    hoverEnabled: !disabled
    cursorShape: disabled ? Qt.ArrowCursor : Qt.PointingHandCursor
    acceptedButtons: Qt.LeftButton | Qt.RightButton

    onPressed: event => {
        if (disabled)
            return;
        if (event.button === Qt.LeftButton) {
            _dragStartX = event.x;
            _dragStartY = event.y;
            _dragActive = false;
            _suppressNextClick = false;
            root.preventStealing = root.dragEnabled;
            triggerPress(event.x, event.y);
        }
    }

    onPositionChanged: event => {
        if (disabled || !root.dragEnabled || !(event.buttons & Qt.LeftButton))
            return;
        const pt = root.mapToItem(null, event.x, event.y);
        _lastSceneX = pt.x;
        _lastSceneY = pt.y;
        if (!_dragActive && Math.hypot(event.x - _dragStartX, event.y - _dragStartY) >= root.dragThreshold) {
            _dragActive = true;
            _suppressNextClick = true;
            rippleFade.restart();
            dragStarted(pt.x, pt.y);
        } else if (_dragActive) {
            dragMoved(pt.x, pt.y);
        }
    }

    onReleased: event => {
        root.preventStealing = false;
        if (_dragActive) {
            _dragActive = false;
            const pt = root.mapToItem(null, event.x, event.y);
            dragFinished(pt.x, pt.y);
        }
    }

    onClicked: event => {
        if (disabled)
            return;
        if (event.button === Qt.RightButton) {
            event.accepted = true;
            contextMenuRequested(event.x, event.y);
        }
    }

    onPressedChanged: {
        if (!pressed && !rippleAnim.running && rippleShape.opacity > 0)
            rippleFade.restart();
    }

    onCanceled: {
        root.preventStealing = false;
        rippleFade.restart();
        if (_dragActive) {
            _dragActive = false;
            dragFinished(_lastSceneX, _lastSceneY);
        }
    }

    onCircleRadiusChanged: {
        if (!pressed && endRadiusAtPress > 0 && circleRadius >= endRadiusAtPress * 0.96 && !rippleFade.running)
            rippleFade.restart();
    }

    NumberAnimation {
        id: rippleAnim

        alwaysRunToEnd: true
        target: root
        property: "circleRadius"
        from: 0
        to: root.endRadius
        duration: Tokens.animNormal
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Tokens.curveStandard
    }

    NumberAnimation {
        id: rippleFade

        target: rippleShape
        property: "opacity"
        to: 0.0
        duration: Tokens.animDefaultEffects
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Tokens.curveExpressiveDefaultEffects
    }

    Rectangle {
        anchors.fill: parent
        topLeftRadius: root.clampRadius(root.topLeftRadius)
        topRightRadius: root.clampRadius(root.topRightRadius)
        bottomLeftRadius: root.clampRadius(root.bottomLeftRadius)
        bottomRightRadius: root.clampRadius(root.bottomRightRadius)
        color: {
            if (root.disabled)
                return "transparent";
            if (root.pressed && (root.pressedButtons & Qt.LeftButton))
                return Theme.withAlpha(root.color, 0.12);
            if (root.containsMouse)
                return Theme.withAlpha(root.color, 0.08);
            return "transparent";
        }

        Behavior on color {
            VeyraColorAnim {
                duration: Tokens.animFastEffects
                easing.bezierCurve: Tokens.curveExpressiveFastEffects
            }
        }
    }

    Shape {
        id: rippleShape

        anchors.fill: parent
        visible: opacity > 0.001 && width > 0 && height > 0
        opacity: 0.0
        preferredRendererType: Shape.CurveRenderer

        ShapePath {
            readonly property real tl: root.clampRadius(root.topLeftRadius)

            strokeWidth: 0
            strokeColor: "transparent"
            fillColor: root.color
            fillGradient: RadialGradient {
                centerX: root.pressX
                centerY: root.pressY
                centerRadius: root.circleRadius > 0.5 ? root.circleRadius : 0.5
                focalX: centerX
                focalY: centerY

                GradientStop {
                    position: 0.0
                    color: Theme.withAlpha(root.color, 1.0)
                }
                GradientStop {
                    position: 0.78
                    color: Theme.withAlpha(root.color, 0.92)
                }
                GradientStop {
                    position: 1.0
                    color: Theme.withAlpha(root.color, 0.0)
                }
            }

            startX: tl
            startY: 0

            PathLine {
                x: root.width - root.clampRadius(root.topRightRadius)
                y: 0
            }
            PathArc {
                relativeX: root.clampRadius(root.topRightRadius)
                relativeY: root.clampRadius(root.topRightRadius)
                radiusX: root.clampRadius(root.topRightRadius)
                radiusY: root.clampRadius(root.topRightRadius)
            }
            PathLine {
                x: root.width
                y: root.height - root.clampRadius(root.bottomRightRadius)
            }
            PathArc {
                relativeX: -root.clampRadius(root.bottomRightRadius)
                relativeY: root.clampRadius(root.bottomRightRadius)
                radiusX: root.clampRadius(root.bottomRightRadius)
                radiusY: root.clampRadius(root.bottomRightRadius)
            }
            PathLine {
                x: root.clampRadius(root.bottomLeftRadius)
                y: root.height
            }
            PathArc {
                relativeX: -root.clampRadius(root.bottomLeftRadius)
                relativeY: -root.clampRadius(root.bottomLeftRadius)
                radiusX: root.clampRadius(root.bottomLeftRadius)
                radiusY: root.clampRadius(root.bottomLeftRadius)
            }
            PathLine {
                x: 0
                y: root.clampRadius(root.topLeftRadius)
            }
            PathArc {
                x: root.clampRadius(root.topLeftRadius)
                y: 0
                radiusX: root.clampRadius(root.topLeftRadius)
                radiusY: root.clampRadius(root.topLeftRadius)
            }
        }
    }
}
