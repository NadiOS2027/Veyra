// SPDX-License-Identifier: MIT
#pragma once

#include <QColor>
#include <QImage>
#include <QPointF>
#include <QRectF>
#include <QSizeF>
#include <QString>
#include <QVector>

class QPainter;

namespace veyra::capture {

enum class AnnotationTool {
    Select = 0,
    Pencil,
    Line,
    Arrow,
    Rectangle,
    FilledRect,
    Circle,
    Marker,
    Text,
    Counter,
    Pixelate,
    Blur,
    Invert
};

struct AnnotationItem {
    AnnotationTool tool = AnnotationTool::Pencil;
    QColor color = QColor(QStringLiteral("#F48FB1"));
    int strokeWidth = 3;
    QVector<QPointF> points;
    QPointF start;
    QPointF end;
    QString text;
    int fontSize = 18;
    int counterNumber = 1;
};

/// Stores annotation stack + full-state undo/redo history and renders vector & pixel-filter annotations.
class AnnotationEngine {
public:
    void clear();
    void snapshotForUndo();
    void push(const AnnotationItem& item);
    bool setItem(int index, const AnnotationItem& item, bool recordUndo = true);
    bool removeAt(int index);
    bool undo();
    bool redo();

    [[nodiscard]] bool canUndo() const { return !m_undoHistory.isEmpty(); }
    [[nodiscard]] bool canRedo() const { return !m_redoHistory.isEmpty(); }
    [[nodiscard]] int count() const { return m_items.size(); }
    [[nodiscard]] const QVector<AnnotationItem>& items() const { return m_items; }
    [[nodiscard]] const AnnotationItem* itemAt(int index) const;
    [[nodiscard]] AnnotationItem* itemAtMut(int index);
    [[nodiscard]] int nextCounterNumber() const;

    static QRectF itemSelectionRect(const AnnotationItem& item);
    static QRectF itemBoundingRect(const AnnotationItem& item);
    static bool hitTestItem(const AnnotationItem& item, const QPointF& logicalPos, qreal tolerance = 8.0);
    [[nodiscard]] int hitTestTopmost(const QPointF& logicalPos, qreal tolerance = 8.0) const;
    static void translateItem(AnnotationItem& item, const QPointF& delta);
    static void resizeItemHandle(AnnotationItem& item, int handleIndex, const QPointF& newPos, bool shiftHeld);
    static void snapPoints(AnnotationTool tool, QPointF& start, QPointF& end, bool shiftHeld);

    static void renderItem(
        QPainter& painter,
        const AnnotationItem& item,
        const QImage& sourceSnapshot,
        const QSizeF& logicalCanvasSize,
        const QPointF& targetOriginInLogical,
        qreal scaleX,
        qreal scaleY);

    void renderAll(
        QPainter& painter,
        const QImage& sourceSnapshot,
        const QSizeF& logicalCanvasSize,
        const QPointF& targetOriginInLogical,
        qreal scaleX,
        qreal scaleY) const;

    [[nodiscard]] QImage renderFinalCropped(
        const QImage& snapshot,
        const QRectF& logicalSelection,
        const QSizeF& logicalCanvasSize) const;

private:
    QVector<AnnotationItem> m_items;
    QVector<QVector<AnnotationItem>> m_undoHistory;
    QVector<QVector<AnnotationItem>> m_redoHistory;
};

} // namespace veyra::capture
