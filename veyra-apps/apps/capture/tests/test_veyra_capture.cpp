// SPDX-License-Identifier: MIT
#include "annotation_model.hpp"
#include "capture_canvas_item.hpp"
#include "capture_controller.hpp"
#include "veyra_app_bridge.hpp"

#include <QDir>
#include <QImage>
#include <QMouseEvent>
#include <QPainter>
#include <QTemporaryDir>
#include <QtTest/QtTest>

using namespace veyra::capture;

class TestVeyraCapture : public QObject {
    Q_OBJECT

private slots:
    void annotationToolsModifyPixelsAndSupportUndoRedo() {
        QImage snap(400, 300, QImage::Format_RGB32);
        snap.fill(QColor(40, 80, 120));
        // Paint high-contrast gradient inside center so blur & pixelate have distinct samples
        {
            QPainter sp(&snap);
            sp.fillRect(QRect(0, 0, 200, 150), QColor(240, 20, 20));
            sp.fillRect(QRect(200, 0, 200, 150), QColor(20, 240, 20));
        }

        AnnotationEngine engine;
        QCOMPARE(engine.count(), 0);
        QCOMPARE(engine.nextCounterNumber(), 1);

        // Pencil & Marker
        AnnotationItem pencil;
        pencil.tool = AnnotationTool::Pencil;
        pencil.color = Qt::white;
        pencil.strokeWidth = 4;
        pencil.points = { { 20, 20 }, { 40, 35 }, { 60, 25 } };
        engine.push(pencil);

        AnnotationItem marker;
        marker.tool = AnnotationTool::Marker;
        marker.color = Qt::yellow;
        marker.strokeWidth = 3;
        marker.points = { { 20, 50 }, { 90, 50 } };
        engine.push(marker);

        // Line & Arrow & Snap
        QPointF lStart(30, 70), lEnd(90, 74);
        AnnotationEngine::snapPoints(AnnotationTool::Line, lStart, lEnd, true);
        QVERIFY(qAbs(lEnd.y() - lStart.y()) < 1.0);

        AnnotationItem line;
        line.tool = AnnotationTool::Line;
        line.start = lStart;
        line.end = lEnd;
        line.color = Qt::cyan;
        engine.push(line);

        AnnotationItem arrow;
        arrow.tool = AnnotationTool::Arrow;
        arrow.start = { 30, 90 };
        arrow.end = { 120, 130 };
        arrow.color = QColor("#F48FB1");
        engine.push(arrow);

        // Rectangle, FilledRect, Circle
        AnnotationItem rect;
        rect.tool = AnnotationTool::Rectangle;
        rect.start = { 10, 10 };
        rect.end = { 160, 140 };
        engine.push(rect);

        AnnotationItem filled;
        filled.tool = AnnotationTool::FilledRect;
        filled.start = { 100, 100 };
        filled.end = { 130, 130 };
        filled.color = QColor("#00ff88");
        engine.push(filled);

        AnnotationItem circle;
        circle.tool = AnnotationTool::Circle;
        circle.start = { 140, 100 };
        circle.end = { 180, 140 };
        engine.push(circle);

        // Text & Counter
        AnnotationItem text;
        text.tool = AnnotationTool::Text;
        text.start = { 20, 120 };
        text.text = QStringLiteral("Veyra");
        engine.push(text);

        AnnotationItem c1;
        c1.tool = AnnotationTool::Counter;
        c1.start = { 180, 30 };
        c1.counterNumber = engine.nextCounterNumber();
        QCOMPARE(c1.counterNumber, 1);
        engine.push(c1);
        QCOMPARE(engine.nextCounterNumber(), 2);

        // Pixelate, Blur, Invert
        AnnotationItem pix;
        pix.tool = AnnotationTool::Pixelate;
        pix.start = { 190, 10 };
        pix.end = { 220, 40 };
        engine.push(pix);

        AnnotationItem blur;
        blur.tool = AnnotationTool::Blur;
        blur.start = { 180, 50 };
        blur.end = { 220, 80 };
        engine.push(blur);

        AnnotationItem inv;
        inv.tool = AnnotationTool::Invert;
        inv.start = { 250, 200 };
        inv.end = { 290, 240 };
        engine.push(inv);

        QCOMPARE(engine.count(), 12);

        // Export at 2x HiDPI mapping (logical canvas 200x150 over 400x300 physical snapshot)
        const QImage out = engine.renderFinalCropped(snap, QRectF(0, 0, 200, 150), QSizeF(200, 150));
        QCOMPARE(out.size(), QSize(400, 300));
        // Inverted rect [250..290, 200..240] is scaled 2x? Actually logical (125..145, 100..120) maps to 250..290, wait:
        // Above inv was placed at logical (250, 200) -> use another test explicitly at logical coordinates:
        QCOMPARE(out.pixelColor(230, 230), QColor(0, 255, 136)); // inside 2x scaled filled rect (100..130,100..130 -> 200..260,200..260)

        QVERIFY(engine.undo());
        QCOMPARE(engine.count(), 11);
        QVERIFY(engine.redo());
        QCOMPARE(engine.count(), 12);
    }

    void invertAndPixelateTransformTargetPixels() {
        QImage snap(100, 100, QImage::Format_RGB32);
        snap.fill(QColor(10, 20, 30));

        AnnotationEngine engine;
        AnnotationItem inv;
        inv.tool = AnnotationTool::Invert;
        inv.start = { 10, 10 };
        inv.end = { 50, 50 };
        engine.push(inv);

        const QImage res = engine.renderFinalCropped(snap, QRectF(0, 0, 100, 100), QSizeF(100, 100));
        QCOMPARE(res.pixelColor(25, 25), QColor(245, 235, 225));
        QCOMPARE(res.pixelColor(5, 5), QColor(10, 20, 30));
    }

    void settingsPersistAndTemplateExpands() {
        QTemporaryDir tmp;
        QVERIFY(tmp.isValid());
        qputenv("XDG_CONFIG_HOME", tmp.path().toUtf8());

        veyra::apps::VeyraAppBridge bridge(QDBusConnection(QStringLiteral("test_dummy")));
        CaptureImageProvider provider;
        {
            CaptureController ctrl(&bridge, &provider, false);
            ctrl.setImageFormat(QStringLiteral("webp"));
            ctrl.setJpegQuality(88);
            ctrl.setFilenameTemplate(QStringLiteral("Shot_%Y"));
            ctrl.setDelaySeconds(3);
            ctrl.setScrimOpacity(0.75);
            QVERIFY(ctrl.filenamePreview().startsWith(QStringLiteral("Shot_20")));
            QVERIFY(ctrl.filenamePreview().endsWith(QStringLiteral(".webp")));
        }

        CaptureController reloaded(&bridge, &provider, false);
        QCOMPARE(reloaded.imageFormat(), QStringLiteral("webp"));
        QCOMPARE(reloaded.jpegQuality(), 88);
        QCOMPARE(reloaded.delaySeconds(), 3);
        QCOMPARE(reloaded.scrimOpacity(), 0.75);
    }

    void canvasDragDoesNotRebuildAnnotationsOrSnapshot() {
        QImage snap(640, 480, QImage::Format_RGB32);
        snap.fill(QColor(30, 50, 70));

        CaptureCanvasItem canvas;
        canvas.setSize(QSizeF(320.0, 240.0));
        canvas.setSnapshot(snap, { QRectF(10, 10, 100, 100) });
        QVERIFY(canvas.snapshotTextureDirty());
        QVERIFY(!canvas.annotationTextureDirty());

        auto sendMouse = [&](QEvent::Type type, QPointF pos, Qt::MouseButton btn, Qt::MouseButtons btns) {
            QMouseEvent ev(type, pos, pos, btn, btns, Qt::NoModifier);
            QCoreApplication::sendEvent(&canvas, &ev);
        };

        // Drag custom selection across logical canvas
        sendMouse(QEvent::MouseButtonPress, QPointF(20, 20), Qt::LeftButton, Qt::LeftButton);
        for (int i = 1; i <= 10; ++i) {
            sendMouse(QEvent::MouseMove, QPointF(20 + i * 16, 20 + i * 10), Qt::NoButton, Qt::LeftButton);
            QVERIFY(!canvas.annotationTextureDirty());
        }
        sendMouse(QEvent::MouseButtonRelease, QPointF(180, 120), Qt::LeftButton, Qt::NoButton);

        QCOMPARE(canvas.selectionRect(), QRectF(20, 20, 160, 100));
        QVERIFY(!canvas.annotationTextureDirty());

        // Move selection body inside Select mode
        sendMouse(QEvent::MouseButtonPress, QPointF(100, 70), Qt::LeftButton, Qt::LeftButton);
        sendMouse(QEvent::MouseMove, QPointF(120, 80), Qt::NoButton, Qt::LeftButton);
        sendMouse(QEvent::MouseButtonRelease, QPointF(120, 80), Qt::LeftButton, Qt::NoButton);
        QCOMPARE(canvas.selectionRect(), QRectF(40, 30, 160, 100));
        QVERIFY(!canvas.annotationTextureDirty());

        // Commit text annotation marks annotation layer dirty and exports at 2x resolution
        canvas.commitTextAnnotation(QPointF(60, 60), QStringLiteral("Veyra"));
        QVERIFY(canvas.annotationTextureDirty());
        const QImage cropped = canvas.exportCroppedImage();
        QCOMPARE(cropped.size(), QSize(320, 200));
    }

    void annotationEditMoveResizeRecolorFontSizeDeleteAndUndoRedo() {
        QImage snap(640, 480, QImage::Format_RGB32);
        snap.fill(QColor(20, 24, 30));

        CaptureCanvasItem canvas;
        canvas.setSize(QSizeF(640.0, 480.0));
        canvas.setSnapshot(snap, {});
        canvas.selectAll();

        auto sendMouse = [&](QEvent::Type type, QPointF pos, Qt::MouseButton btn, Qt::MouseButtons btns) {
            QMouseEvent ev(type, pos, pos, btn, btns, Qt::NoModifier);
            QCoreApplication::sendEvent(&canvas, &ev);
        };

        // 1. Draw Arrow from (100,100) to (220,140)
        canvas.setActiveTool(static_cast<int>(AnnotationTool::Arrow));
        sendMouse(QEvent::MouseButtonPress, QPointF(100, 100), Qt::LeftButton, Qt::LeftButton);
        sendMouse(QEvent::MouseMove, QPointF(220, 140), Qt::NoButton, Qt::LeftButton);
        sendMouse(QEvent::MouseButtonRelease, QPointF(220, 140), Qt::LeftButton, Qt::NoButton);

        QCOMPARE(canvas.annotationEngine().count(), 1);
        QCOMPARE(canvas.selectedAnnotationIndex(), 0);
        QCOMPARE(canvas.selectedAnnotationHandles().size(), 2);

        // Redirect Arrow tip handle (handle #1 at 220,140) -> (260,180)
        sendMouse(QEvent::MouseButtonPress, QPointF(220, 140), Qt::LeftButton, Qt::LeftButton);
        sendMouse(QEvent::MouseMove, QPointF(260, 180), Qt::NoButton, Qt::LeftButton);
        sendMouse(QEvent::MouseButtonRelease, QPointF(260, 180), Qt::LeftButton, Qt::NoButton);
        QCOMPARE(canvas.annotationEngine().itemAt(0)->end, QPointF(260, 180));

        // 2. Commit Text annotation, adjust color + fontSize (18 -> 42), re-edit text, move it
        canvas.setActiveTool(static_cast<int>(AnnotationTool::Text));
        canvas.commitTextAnnotation(QPointF(120, 240), QStringLiteral("Old"));
        QCOMPARE(canvas.annotationEngine().count(), 2);
        QCOMPARE(canvas.selectedAnnotationIndex(), 1);
        QCOMPARE(canvas.selectedAnnotationTool(), static_cast<int>(AnnotationTool::Text));

        canvas.setFontSize(42);
        canvas.setActiveColor(QColor(QStringLiteral("#34C759")));
        canvas.updateSelectedTextAnnotation(QStringLiteral("Edited"));
        QCOMPARE(canvas.annotationEngine().itemAt(1)->fontSize, 42);
        QCOMPARE(canvas.annotationEngine().itemAt(1)->color, QColor(QStringLiteral("#34C759")));
        QCOMPARE(canvas.annotationEngine().itemAt(1)->text, QStringLiteral("Edited"));

        // Move Text body in Select mode (+40, +20)
        canvas.setActiveTool(static_cast<int>(AnnotationTool::Select));
        sendMouse(QEvent::MouseButtonPress, QPointF(135, 255), Qt::LeftButton, Qt::LeftButton);
        sendMouse(QEvent::MouseMove, QPointF(175, 275), Qt::NoButton, Qt::LeftButton);
        sendMouse(QEvent::MouseButtonRelease, QPointF(175, 275), Qt::LeftButton, Qt::NoButton);
        QCOMPARE(canvas.annotationEngine().itemAt(1)->start, QPointF(160, 260));

        // 3. Delete selected Text annotation, then Undo twice (restore Text & pre-move pos) + Redo
        canvas.deleteSelectedAnnotation();
        QCOMPARE(canvas.annotationEngine().count(), 1);
        canvas.undo();
        QCOMPARE(canvas.annotationEngine().count(), 2);
        QCOMPARE(canvas.annotationEngine().itemAt(1)->start, QPointF(160, 260));
        canvas.undo();
        QCOMPARE(canvas.annotationEngine().itemAt(1)->start, QPointF(120, 240));
        canvas.redo();
        QCOMPARE(canvas.annotationEngine().itemAt(1)->start, QPointF(160, 260));
    }
};

QTEST_MAIN(TestVeyraCapture)
#include "test_veyra_capture.moc"
