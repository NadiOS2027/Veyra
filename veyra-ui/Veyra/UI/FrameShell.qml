import QtQuick

// Pure QML outer frame with rounded inner desktop cutout.
// Renders the outer bar + top/right/bottom border while keeping the desktop interior transparent.
Canvas {
    id: root

    property color frameColor: Theme.withAlpha(Theme.surface, Theme.surfaceOpacity)
    property color innerOutlineColor: Theme.withAlpha(Theme.outlineVariant, 0.35)
    property real leftMargin: Tokens.barWidth
    property real topMargin: Tokens.borderThickness
    property real rightMargin: Tokens.borderThickness
    property real bottomMargin: Tokens.borderThickness
    property real cutoutRadius: Tokens.borderRounding

    onFrameColorChanged: requestPaint()
    onInnerOutlineColorChanged: requestPaint()
    onLeftMarginChanged: requestPaint()
    onTopMarginChanged: requestPaint()
    onRightMarginChanged: requestPaint()
    onBottomMarginChanged: requestPaint()
    onCutoutRadiusChanged: requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()

    onPaint: {
        const ctx = getContext("2d");
        ctx.reset();
        ctx.clearRect(0, 0, width, height);

        const ix = Math.max(0, leftMargin);
        const iy = Math.max(0, topMargin);
        const iw = Math.max(0, width - ix - Math.max(0, rightMargin));
        const ih = Math.max(0, height - iy - Math.max(0, bottomMargin));
        const r = Math.max(0, Math.min(cutoutRadius, iw / 2, ih / 2));

        // Outer rectangle (clockwise) + rounded inner cutout (counter-clockwise via evenodd)
        ctx.beginPath();
        ctx.rect(0, 0, width, height);

        if (iw > 0 && ih > 0) {
            ctx.moveTo(ix + r, iy);
            ctx.lineTo(ix + iw - r, iy);
            if (r > 0) {
                ctx.arcTo(ix + iw, iy, ix + iw, iy + r, r);
            }
            ctx.lineTo(ix + iw, iy + ih - r);
            if (r > 0) {
                ctx.arcTo(ix + iw, iy + ih, ix + iw - r, iy + ih, r);
            }
            ctx.lineTo(ix + r, iy + ih);
            if (r > 0) {
                ctx.arcTo(ix, iy + ih, ix, iy + ih - r, r);
            }
            ctx.lineTo(ix, iy + r);
            if (r > 0) {
                ctx.arcTo(ix, iy, ix + r, iy, r);
            }
            ctx.closePath();
        }

        ctx.fillStyle = frameColor;
        ctx.fill("evenodd");

        if (iw > 0 && ih > 0 && innerOutlineColor.a > 0.0) {
            ctx.beginPath();
            ctx.moveTo(ix + r, iy);
            ctx.lineTo(ix + iw - r, iy);
            if (r > 0) {
                ctx.arcTo(ix + iw, iy, ix + iw, iy + r, r);
            }
            ctx.lineTo(ix + iw, iy + ih - r);
            if (r > 0) {
                ctx.arcTo(ix + iw, iy + ih, ix + iw - r, iy + ih, r);
            }
            ctx.lineTo(ix + r, iy + ih);
            if (r > 0) {
                ctx.arcTo(ix, iy + ih, ix, iy + ih - r, r);
            }
            ctx.lineTo(ix, iy + r);
            if (r > 0) {
                ctx.arcTo(ix, iy, ix + r, iy, r);
            }
            ctx.closePath();
            ctx.lineWidth = 1.0;
            ctx.strokeStyle = innerOutlineColor;
            ctx.stroke();
        }
    }
}
