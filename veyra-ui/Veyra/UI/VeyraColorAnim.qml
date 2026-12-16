import QtQuick

ColorAnimation {
    duration: Tokens.animDefaultEffects
    easing.type: Easing.BezierSpline
    easing.bezierCurve: Tokens.curveExpressiveDefaultEffects
}
