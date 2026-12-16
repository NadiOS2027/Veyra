// SPDX-License-Identifier: MIT
#pragma once

#include "annotation_model.hpp"

#include <QColor>
#include <QImage>
#include <QPointF>
#include <QQuickItem>
#include <QRectF>
#include <QString>
#include <QVariantList>
#include <QVector>

namespace veyra::capture {

/// GPU-composited interactive selection & annotation canvas via Qt Quick Scene Graph.
class CaptureCanvasItem : public QQuickItem {
    Q_OBJECT

    Q_PROPERTY(QRectF selectionRect READ selectionRect NOTIFY selectionChanged)
    Q_PROPERTY(bool hasSelection READ hasSelection NOTIFY selectionChanged)
    Q_PROPERTY(bool interacting READ interacting NOTIFY interactingChanged)
    Q_PROPERTY(QRectF hoveredWindowRect READ hoveredWindowRect NOTIFY hoveredWindowChanged)
    Q_PROPERTY(int activeTool READ activeTool WRITE setActiveTool NOTIFY activeToolChanged)
    Q_PROPERTY(QColor activeColor READ activeColor WRITE setActiveColor NOTIFY activeColorChanged)
    Q_PROPERTY(int strokeWidth READ strokeWidth WRITE setStrokeWidth NOTIFY strokeWidthChanged)
    Q_PROPERTY(int fontSize READ fontSize WRITE setFontSize NOTIFY fontSizeChanged)
    Q_PROPERTY(qreal scrimOpacity READ scrimOpacity WRITE setScrimOpacity NOTIFY scrimOpacityChanged)
    Q_PROPERTY(QColor accentColor READ accentColor WRITE setAccentColor NOTIFY accentColorChanged)
    Q_PROPERTY(bool canUndo READ canUndo NOTIFY historyChanged)
    Q_PROPERTY(bool canRedo READ canRedo NOTIFY historyChanged)
    Q_PROPERTY(int selectedAnnotationIndex READ selectedAnnotationIndex NOTIFY selectedAnnotationChanged)
    Q_PROPERTY(bool hasSelectedAnnotation READ hasSelectedAnnotation NOTIFY selectedAnnotationChanged)
    Q_PROPERTY(int selectedAnnotationTool READ selectedAnnotationTool NOTIFY selectedAnnotationChanged)
    Q_PROPERTY(QRectF selectedAnnotationBounds READ selectedAnnotationBounds NOTIFY selectedAnnotationChanged)
    Q_PROPERTY(QVariantList selectedAnnotationHandles READ selectedAnnotationHandles NOTIFY selectedAnnotationChanged)
    Q_PROPERTY(QPointF cursorPos READ cursorPos NOTIFY cursorChanged)
    Q_PROPERTY(QColor cursorColor READ cursorColor NOTIFY cursorChanged)
    Q_PROPERTY(QString cursorHex READ cursorHex NOTIFY cursorChanged)
    Q_PROPERTY(bool cursorInside READ cursorInside NOTIFY cursorChanged)
    Q_PROPERTY(int snapshotWidth READ snapshotWidth NOTIFY snapshotChanged)
    Q_PROPERTY(int snapshotHeight READ snapshotHeight NOTIFY snapshotChanged)

public:
    enum HandlePos {
        HandleNone = 0,
        HandleTopLeft,
        HandleTop,
        HandleTopRight,
        HandleRight,
        HandleBottomRight,
        HandleBottom,
        HandleBottomLeft,
        HandleLeft,
        HandleMoveBody
    };

    explicit CaptureCanvasItem(QQuickItem* parent = nullptr);

    void setSnapshot(const QImage& snapshot, const QVector<QRectF>& windowRects);
    [[nodiscard]] const QImage& snapshot() const { return m_snapshot; }
    [[nodiscard]] QImage exportCroppedImage() const;

    [[nodiscard]] QRectF selectionRect() const { return m_selectionRect; }
    [[nodiscard]] bool hasSelection() const { return m_selectionRect.width() >= 2.0 && m_selectionRect.height() >= 2.0; }
    [[nodiscard]] bool interacting() const { return m_interacting; }
    [[nodiscard]] QRectF hoveredWindowRect() const { return m_hoveredWindowRect; }
    [[nodiscard]] int activeTool() const { return static_cast<int>(m_activeTool); }
    void setActiveTool(int tool);
    [[nodiscard]] QColor activeColor() const { return m_activeColor; }
    void setActiveColor(const QColor& c);
    [[nodiscard]] int strokeWidth() const { return m_strokeWidth; }
    void setStrokeWidth(int w);
    [[nodiscard]] int fontSize() const { return m_fontSize; }
    void setFontSize(int sz);
    [[nodiscard]] qreal scrimOpacity() const { return m_scrimOpacity; }
    void setScrimOpacity(qreal op);
    [[nodiscard]] QColor accentColor() const { return m_accentColor; }
    void setAccentColor(const QColor& c);
    [[nodiscard]] bool canUndo() const { return m_engine.canUndo(); }
    [[nodiscard]] bool canRedo() const { return m_engine.canRedo(); }

    [[nodiscard]] int selectedAnnotationIndex() const { return m_selectedAnnotation; }
    [[nodiscard]] bool hasSelectedAnnotation() const;
    [[nodiscard]] int selectedAnnotationTool() const;
    [[nodiscard]] QRectF selectedAnnotationBounds() const;
    [[nodiscard]] QVariantList selectedAnnotationHandles() const;
    [[nodiscard]] const AnnotationEngine& annotationEngine() const { return m_engine; }

    [[nodiscard]] QPointF cursorPos() const { return m_cursorPos; }
    [[nodiscard]] QColor cursorColor() const { return m_cursorColor; }
    [[nodiscard]] QString cursorHex() const { return m_cursorColor.name(QColor::HexRgb).toUpper(); }
    [[nodiscard]] bool cursorInside() const { return m_cursorInside; }
    [[nodiscard]] int snapshotWidth() const { return m_snapshot.width(); }
    [[nodiscard]] int snapshotHeight() const { return m_snapshot.height(); }

    [[nodiscard]] int snapshotUploads() const { return m_snapshotUploads; }
    [[nodiscard]] int annotationUploads() const { return m_annotationUploads; }
    [[nodiscard]] bool snapshotTextureDirty() const { return m_snapshotTextureDirty; }
    [[nodiscard]] bool annotationTextureDirty() const { return m_annotationTextureDirty; }

    Q_INVOKABLE void undo();
    Q_INVOKABLE void redo();
    Q_INVOKABLE void clearSelection();
    Q_INVOKABLE void selectAll();
    Q_INVOKABLE void commitTextAnnotation(const QPointF& logicalPos, const QString& text);
    Q_INVOKABLE void updateSelectedTextAnnotation(const QString& text);
    Q_INVOKABLE void deleteSelectedAnnotation();
    Q_INVOKABLE void clearAnnotationSelection();
    Q_INVOKABLE void nudgeSelection(qreal dx, qreal dy, bool resizeMode = false);

signals:
    void selectionChanged();
    void interactingChanged();
    void hoveredWindowChanged();
    void activeToolChanged();
    void activeColorChanged();
    void strokeWidthChanged();
    void fontSizeChanged();
    void scrimOpacityChanged();
    void accentColorChanged();
    void historyChanged();
    void selectedAnnotationChanged();
    void cursorChanged();
    void snapshotChanged();
    void textEditRequested(qreal x, qreal y);
    void textReeditRequested(int index, qreal x, qreal y, const QString& currentText);
    void doubleClickedCopy();
    void cancelled();

protected:
    QSGNode* updatePaintNode(QSGNode* oldNode, UpdatePaintNodeData* data) override;
    void geometryChange(const QRectF& newGeometry, const QRectF& oldGeometry) override;
    void hoverEnterEvent(QHoverEvent* event) override;
    void hoverMoveEvent(QHoverEvent* event) override;
    void hoverLeaveEvent(QHoverEvent* event) override;
    void mousePressEvent(QMouseEvent* event) override;
    void mouseMoveEvent(QMouseEvent* event) override;
    void mouseReleaseEvent(QMouseEvent* event) override;
    void mouseDoubleClickEvent(QMouseEvent* event) override;
    void wheelEvent(QWheelEvent* event) override;

private:
    enum class DragMode {
        None,
        Selecting,
        MovingSelection,
        ResizingSelection,
        DrawingAnnotation,
        MovingAnnotation,
        ResizingAnnotation
    };

    void ensureCommittedLayer();
    [[nodiscard]] QImage buildAnnotationUploadImage(QRectF* targetRect);
    void selectAnnotation(int index);
    [[nodiscard]] int hitTestAnnotationHandle(const QPointF& pos) const;
    [[nodiscard]] QVector<QPointF> selectedHandlePositions() const;
    void updateHoverCursorAndWindow(const QPointF& pos);
    void updateCursorSample(const QPointF& pos, bool inside);
    void applyCursorShape(Qt::CursorShape shape);
    [[nodiscard]] HandlePos hitTestHandle(const QPointF& pos) const;
    [[nodiscard]] QRectF clampToBounds(const QRectF& r) const;
    [[nodiscard]] QPointF clampPoint(const QPointF& p) const;

    QImage m_snapshot;
    QImage m_committedLayer;
    bool m_snapshotTextureDirty = false;
    bool m_committedDirty = false;
    bool m_annotationTextureDirty = false;
    int m_snapshotUploads = 0;
    int m_annotationUploads = 0;

    AnnotationEngine m_engine;
    QVector<QRectF> m_windowRects;

    QRectF m_selectionRect;
    QRectF m_hoveredWindowRect;
    AnnotationTool m_activeTool = AnnotationTool::Select;
    QColor m_activeColor = QColor(QStringLiteral("#F48FB1"));
    QColor m_accentColor = QColor(QStringLiteral("#F48FB1"));
    int m_strokeWidth = 3;
    int m_fontSize = 18;
    qreal m_scrimOpacity = 0.56;

    DragMode m_dragMode = DragMode::None;
    HandlePos m_resizeHandle = HandleNone;
    Qt::CursorShape m_cursorShape = Qt::CrossCursor;
    bool m_interacting = false;
    bool m_movedDuringPress = false;
    QPointF m_pressPos;
    QRectF m_pressSelection;

    int m_selectedAnnotation = -1;
    int m_annotHandleIndex = -1;
    AnnotationItem m_pressAnnotItem;
    bool m_annotDragSnapshotTaken = false;

    AnnotationItem m_draftItem;
    bool m_hasDraftItem = false;

    int m_dragEventCount = 0;
    double m_dragEventUsTotal = 0.0;

    QPointF m_cursorPos;
    QColor m_cursorColor = Qt::black;
    bool m_cursorInside = false;
};

/// GPU-composited nearest-neighbor pixel loupe backed by the single uploaded screen texture.
class LoupePreviewItem : public QQuickItem {
    Q_OBJECT

    Q_PROPERTY(QObject* canvas READ canvas WRITE setCanvas NOTIFY canvasChanged)
    Q_PROPERTY(QPointF cursorPos READ cursorPos WRITE setCursorPos NOTIFY cursorPosChanged)
    Q_PROPERTY(int zoomFactor READ zoomFactor WRITE setZoomFactor NOTIFY zoomFactorChanged)
    Q_PROPERTY(QColor accentColor READ accentColor WRITE setAccentColor NOTIFY accentColorChanged)

public:
    explicit LoupePreviewItem(QQuickItem* parent = nullptr);

    [[nodiscard]] QObject* canvas() const { return m_canvas; }
    void setCanvas(QObject* canvasObj);
    [[nodiscard]] QPointF cursorPos() const { return m_cursorPos; }
    void setCursorPos(const QPointF& pos);
    [[nodiscard]] int zoomFactor() const { return m_zoomFactor; }
    void setZoomFactor(int zoom);
    [[nodiscard]] QColor accentColor() const { return m_accentColor; }
    void setAccentColor(const QColor& c);

signals:
    void canvasChanged();
    void cursorPosChanged();
    void zoomFactorChanged();
    void accentColorChanged();

protected:
    QSGNode* updatePaintNode(QSGNode* oldNode, UpdatePaintNodeData* data) override;

private:
    CaptureCanvasItem* m_canvas = nullptr;
    QPointF m_cursorPos;
    int m_zoomFactor = 5;
    QColor m_accentColor = QColor(QStringLiteral("#F48FB1"));
    bool m_snapshotTextureDirty = true;
};

} // namespace veyra::capture
