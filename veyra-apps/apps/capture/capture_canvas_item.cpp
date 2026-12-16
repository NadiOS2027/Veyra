// SPDX-License-Identifier: MIT
#include "capture_canvas_item.hpp"

#include <QCursor>
#include <QHoverEvent>
#include <QMouseEvent>
#include <QPainter>
#include <QQuickWindow>
#include <QSGClipNode>
#include <QSGNode>
#include <QSGSimpleRectNode>
#include <QSGSimpleTextureNode>
#include <QSGTexture>
#include <QVariantMap>
#include <QWheelEvent>

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>

namespace veyra::capture {

namespace {

constexpr qreal kHandleHitRadius = 11.0;

std::array<std::pair<CaptureCanvasItem::HandlePos, QPointF>, 8> handlePointsForRect(const QRectF& r) {
    const qreal cx = r.center().x();
    const qreal cy = r.center().y();
    return { {
        { CaptureCanvasItem::HandleTopLeft, r.topLeft() },
        { CaptureCanvasItem::HandleTop, QPointF(cx, r.top()) },
        { CaptureCanvasItem::HandleTopRight, r.topRight() },
        { CaptureCanvasItem::HandleRight, QPointF(r.right(), cy) },
        { CaptureCanvasItem::HandleBottomRight, r.bottomRight() },
        { CaptureCanvasItem::HandleBottom, QPointF(cx, r.bottom()) },
        { CaptureCanvasItem::HandleBottomLeft, r.bottomLeft() },
        { CaptureCanvasItem::HandleLeft, QPointF(r.left(), cy) },
    } };
}

Qt::CursorShape cursorForHandle(CaptureCanvasItem::HandlePos h) {
    switch (h) {
    case CaptureCanvasItem::HandleTopLeft:
    case CaptureCanvasItem::HandleBottomRight:
        return Qt::SizeFDiagCursor;
    case CaptureCanvasItem::HandleTopRight:
    case CaptureCanvasItem::HandleBottomLeft:
        return Qt::SizeBDiagCursor;
    case CaptureCanvasItem::HandleTop:
    case CaptureCanvasItem::HandleBottom:
        return Qt::SizeVerCursor;
    case CaptureCanvasItem::HandleLeft:
    case CaptureCanvasItem::HandleRight:
        return Qt::SizeHorCursor;
    case CaptureCanvasItem::HandleMoveBody:
        return Qt::SizeAllCursor;
    case CaptureCanvasItem::HandleNone:
    default:
        return Qt::CrossCursor;
    }
}

void setHollowBoxRects(
    std::array<QSGSimpleRectNode*, 4>& edges,
    const QRectF& box,
    qreal thickness,
    const QColor& color) {
    if (box.isEmpty() || thickness <= 0.0) {
        for (auto* n : edges)
            n->setRect(QRectF());
        return;
    }

    const qreal bw = std::min({ thickness, box.width() * 0.5, box.height() * 0.5 });
    const qreal innerH = std::max<qreal>(0.0, box.height() - 2.0 * bw);
    edges[0]->setRect(QRectF(box.left(), box.top(), box.width(), bw));
    edges[1]->setRect(QRectF(box.left(), box.bottom() - bw, box.width(), bw));
    edges[2]->setRect(QRectF(box.left(), box.top() + bw, bw, innerH));
    edges[3]->setRect(QRectF(box.right() - bw, box.top() + bw, bw, innerH));
    for (auto* n : edges)
        n->setColor(color);
}

struct CanvasRootNode final : public QSGNode {
    QSGNode* snapHolder = nullptr;
    QSGSimpleTextureNode* snapNode = nullptr;
    QSGNode* annotHolder = nullptr;
    QSGClipNode* annotClipNode = nullptr;
    QSGSimpleTextureNode* annotTexNode = nullptr;
    std::array<QSGSimpleRectNode*, 4> scrimNodes{};
    QSGSimpleRectNode* hoverTintNode = nullptr;
    std::array<QSGSimpleRectNode*, 4> borderNodes{};

    CanvasRootNode() {
        snapHolder = new QSGNode();
        snapHolder->setFlag(QSGNode::OwnedByParent);
        appendChildNode(snapHolder);

        annotHolder = new QSGNode();
        annotHolder->setFlag(QSGNode::OwnedByParent);
        appendChildNode(annotHolder);

        for (auto*& n : scrimNodes) {
            n = new QSGSimpleRectNode();
            n->setFlag(QSGNode::OwnedByParent);
            appendChildNode(n);
        }

        hoverTintNode = new QSGSimpleRectNode();
        hoverTintNode->setFlag(QSGNode::OwnedByParent);
        appendChildNode(hoverTintNode);

        for (auto*& n : borderNodes) {
            n = new QSGSimpleRectNode();
            n->setFlag(QSGNode::OwnedByParent);
            appendChildNode(n);
        }
    }
};

struct LoupeRootNode final : public QSGSimpleRectNode {
    QSGNode* texHolder = nullptr;
    QSGSimpleTextureNode* texNode = nullptr;
    QSGSimpleRectNode* hLine = nullptr;
    QSGSimpleRectNode* vLine = nullptr;
    std::array<QSGSimpleRectNode*, 4> boxEdges{};

    LoupeRootNode() {
        texHolder = new QSGNode();
        texHolder->setFlag(QSGNode::OwnedByParent);
        appendChildNode(texHolder);

        hLine = new QSGSimpleRectNode();
        hLine->setFlag(QSGNode::OwnedByParent);
        appendChildNode(hLine);

        vLine = new QSGSimpleRectNode();
        vLine->setFlag(QSGNode::OwnedByParent);
        appendChildNode(vLine);

        for (auto*& e : boxEdges) {
            e = new QSGSimpleRectNode();
            e->setFlag(QSGNode::OwnedByParent);
            appendChildNode(e);
        }
    }
};

} // namespace

CaptureCanvasItem::CaptureCanvasItem(QQuickItem* parent)
    : QQuickItem(parent) {
    setFlag(ItemHasContents, true);
    setAcceptedMouseButtons(Qt::LeftButton | Qt::RightButton);
    setAcceptHoverEvents(true);
    setCursor(Qt::CrossCursor);
}

void CaptureCanvasItem::applyCursorShape(Qt::CursorShape shape) {
    if (m_cursorShape == shape)
        return;
    m_cursorShape = shape;
    setCursor(shape);
}

bool CaptureCanvasItem::hasSelectedAnnotation() const {
    return m_selectedAnnotation >= 0 && m_selectedAnnotation < m_engine.count();
}

int CaptureCanvasItem::selectedAnnotationTool() const {
    const AnnotationItem* item = m_engine.itemAt(m_selectedAnnotation);
    return item ? static_cast<int>(item->tool) : 0;
}

QRectF CaptureCanvasItem::selectedAnnotationBounds() const {
    const AnnotationItem* item = m_engine.itemAt(m_selectedAnnotation);
    return item ? AnnotationEngine::itemSelectionRect(*item) : QRectF();
}

QVector<QPointF> CaptureCanvasItem::selectedHandlePositions() const {
    const AnnotationItem* item = m_engine.itemAt(m_selectedAnnotation);
    if (!item)
        return {};
    if (item->tool == AnnotationTool::Line || item->tool == AnnotationTool::Arrow)
        return { item->start, item->end };
    if (item->tool == AnnotationTool::Rectangle || item->tool == AnnotationTool::FilledRect
        || item->tool == AnnotationTool::Circle || item->tool == AnnotationTool::Pixelate
        || item->tool == AnnotationTool::Blur || item->tool == AnnotationTool::Invert) {
        const QRectF r = QRectF(item->start, item->end).normalized();
        return { r.topLeft(), r.topRight(), r.bottomRight(), r.bottomLeft() };
    }
    return {};
}

QVariantList CaptureCanvasItem::selectedAnnotationHandles() const {
    QVariantList list;
    const QVector<QPointF> pts = selectedHandlePositions();
    list.reserve(pts.size());
    for (const QPointF& pt : pts) {
        list.append(QVariantMap{
            { QStringLiteral("x"), pt.x() },
            { QStringLiteral("y"), pt.y() },
        });
    }
    return list;
}

void CaptureCanvasItem::selectAnnotation(int index) {
    const int validIdx = (index >= 0 && index < m_engine.count()) ? index : -1;
    const bool changed = (m_selectedAnnotation != validIdx);
    m_selectedAnnotation = validIdx;

    if (const AnnotationItem* item = m_engine.itemAt(validIdx)) {
        if (item->color.isValid() && m_activeColor != item->color) {
            m_activeColor = item->color;
            emit activeColorChanged();
        }
        const int nextW = std::clamp(item->strokeWidth, 1, 32);
        if (m_strokeWidth != nextW) {
            m_strokeWidth = nextW;
            emit strokeWidthChanged();
        }
        const int nextF = std::clamp(item->fontSize, 10, 96);
        if (m_fontSize != nextF) {
            m_fontSize = nextF;
            emit fontSizeChanged();
        }
    }
    if (changed)
        emit selectedAnnotationChanged();
}

int CaptureCanvasItem::hitTestAnnotationHandle(const QPointF& pos) const {
    const QVector<QPointF> pts = selectedHandlePositions();
    for (int i = 0; i < pts.size(); ++i) {
        if (std::hypot(pos.x() - pts[i].x(), pos.y() - pts[i].y()) <= kHandleHitRadius)
            return i;
    }
    return -1;
}

void CaptureCanvasItem::setSnapshot(const QImage& snapshot, const QVector<QRectF>& windowRects) {
    m_snapshot = snapshot;
    m_windowRects = windowRects;
    m_engine.clear();
    m_selectionRect = QRectF();
    m_hoveredWindowRect = QRectF();
    m_activeTool = AnnotationTool::Select;
    m_dragMode = DragMode::None;
    m_selectedAnnotation = -1;
    m_annotHandleIndex = -1;
    m_interacting = false;
    m_hasDraftItem = false;
    m_snapshotTextureDirty = !m_snapshot.isNull();
    m_committedDirty = false;
    m_annotationTextureDirty = false;
    m_committedLayer = QImage();

    applyCursorShape(Qt::CrossCursor);

    emit snapshotChanged();
    emit selectionChanged();
    emit hoveredWindowChanged();
    emit activeToolChanged();
    emit interactingChanged();
    emit historyChanged();
    emit selectedAnnotationChanged();
    update();
}

QImage CaptureCanvasItem::exportCroppedImage() const {
    if (m_snapshot.isNull())
        return {};
    const QRectF sel = hasSelection() ? m_selectionRect : QRectF(0.0, 0.0, width(), height());
    return m_engine.renderFinalCropped(m_snapshot, sel, QSizeF(width(), height()));
}

void CaptureCanvasItem::setActiveTool(int tool) {
    const int clamped = std::clamp(tool, 0, static_cast<int>(AnnotationTool::Invert));
    const auto next = static_cast<AnnotationTool>(clamped);
    if (m_activeTool == next)
        return;
    m_activeTool = next;
    if (m_selectedAnnotation >= 0 && m_activeTool != AnnotationTool::Select) {
        if (const AnnotationItem* sel = m_engine.itemAt(m_selectedAnnotation)) {
            if (sel->tool != m_activeTool)
                clearAnnotationSelection();
        }
    }
    if (hasSelection())
        updateHoverCursorAndWindow(m_cursorPos);
    emit activeToolChanged();
}

void CaptureCanvasItem::setActiveColor(const QColor& c) {
    if (!c.isValid())
        return;
    const bool uiChanged = (m_activeColor != c);
    m_activeColor = c;
    if (uiChanged)
        emit activeColorChanged();

    if (AnnotationItem* item = m_engine.itemAtMut(m_selectedAnnotation)) {
        if (item->color != c) {
            m_engine.snapshotForUndo();
            item->color = c;
            m_committedDirty = true;
            m_annotationTextureDirty = true;
            emit historyChanged();
            emit selectedAnnotationChanged();
            update();
        }
    }
}

void CaptureCanvasItem::setStrokeWidth(int w) {
    const int next = std::clamp(w, 1, 32);
    const bool uiChanged = (m_strokeWidth != next);
    m_strokeWidth = next;
    if (uiChanged)
        emit strokeWidthChanged();

    if (AnnotationItem* item = m_engine.itemAtMut(m_selectedAnnotation)) {
        if (item->tool != AnnotationTool::Text && item->strokeWidth != next) {
            m_engine.snapshotForUndo();
            item->strokeWidth = next;
            m_committedDirty = true;
            m_annotationTextureDirty = true;
            emit historyChanged();
            emit selectedAnnotationChanged();
            update();
        }
    }
}

void CaptureCanvasItem::setFontSize(int sz) {
    const int next = std::clamp(sz, 10, 96);
    const bool uiChanged = (m_fontSize != next);
    m_fontSize = next;
    if (uiChanged)
        emit fontSizeChanged();

    if (AnnotationItem* item = m_engine.itemAtMut(m_selectedAnnotation)) {
        if (item->tool == AnnotationTool::Text && item->fontSize != next) {
            m_engine.snapshotForUndo();
            item->fontSize = next;
            m_committedDirty = true;
            m_annotationTextureDirty = true;
            emit historyChanged();
            emit selectedAnnotationChanged();
            update();
        }
    }
}

void CaptureCanvasItem::setScrimOpacity(qreal op) {
    const qreal next = std::clamp<qreal>(op, 0.1, 0.9);
    if (std::abs(m_scrimOpacity - next) < 0.001)
        return;
    m_scrimOpacity = next;
    emit scrimOpacityChanged();
    update();
}

void CaptureCanvasItem::setAccentColor(const QColor& c) {
    if (!c.isValid() || m_accentColor == c)
        return;
    m_accentColor = c;
    emit accentColorChanged();
    update();
}

void CaptureCanvasItem::undo() {
    if (!m_engine.undo())
        return;
    if (m_selectedAnnotation >= m_engine.count())
        selectAnnotation(m_engine.count() - 1);
    else if (m_selectedAnnotation >= 0)
        emit selectedAnnotationChanged();
    m_committedDirty = true;
    m_annotationTextureDirty = true;
    emit historyChanged();
    update();
}

void CaptureCanvasItem::redo() {
    if (!m_engine.redo())
        return;
    if (m_selectedAnnotation >= m_engine.count())
        selectAnnotation(m_engine.count() - 1);
    else if (m_selectedAnnotation >= 0)
        emit selectedAnnotationChanged();
    m_committedDirty = true;
    m_annotationTextureDirty = true;
    emit historyChanged();
    update();
}

void CaptureCanvasItem::clearSelection() {
    m_selectionRect = QRectF();
    m_engine.clear();
    m_selectedAnnotation = -1;
    m_annotHandleIndex = -1;
    m_committedDirty = false;
    m_annotationTextureDirty = false;
    m_committedLayer = QImage();
    m_activeTool = AnnotationTool::Select;
    applyCursorShape(Qt::CrossCursor);
    emit activeToolChanged();
    emit selectedAnnotationChanged();
    emit historyChanged();
    emit selectionChanged();
    update();
}

void CaptureCanvasItem::clearAnnotationSelection() {
    if (m_selectedAnnotation == -1)
        return;
    m_selectedAnnotation = -1;
    m_annotHandleIndex = -1;
    emit selectedAnnotationChanged();
}

void CaptureCanvasItem::deleteSelectedAnnotation() {
    if (!hasSelectedAnnotation())
        return;
    if (!m_engine.removeAt(m_selectedAnnotation))
        return;
    m_selectedAnnotation = -1;
    m_annotHandleIndex = -1;
    m_committedDirty = m_engine.count() > 0;
    m_annotationTextureDirty = true;
    if (m_engine.count() == 0)
        m_committedLayer = QImage();
    emit selectedAnnotationChanged();
    emit historyChanged();
    update();
}

void CaptureCanvasItem::selectAll() {
    if (width() <= 0.0 || height() <= 0.0)
        return;
    m_hoveredWindowRect = QRectF();
    m_selectionRect = QRectF(0.0, 0.0, width(), height());
    emit hoveredWindowChanged();
    emit selectionChanged();
    update();
}

void CaptureCanvasItem::commitTextAnnotation(const QPointF& logicalPos, const QString& text) {
    if (text.trimmed().isEmpty())
        return;

    AnnotationItem item;
    item.tool = AnnotationTool::Text;
    item.color = m_activeColor;
    item.strokeWidth = m_strokeWidth;
    item.fontSize = m_fontSize;
    item.start = clampPoint(logicalPos);
    item.text = text;
    m_engine.push(item);
    m_committedDirty = true;
    m_annotationTextureDirty = true;
    selectAnnotation(m_engine.count() - 1);
    emit historyChanged();
    update();
}

void CaptureCanvasItem::updateSelectedTextAnnotation(const QString& text) {
    if (!hasSelectedAnnotation())
        return;
    if (text.trimmed().isEmpty()) {
        deleteSelectedAnnotation();
        return;
    }
    AnnotationItem* item = m_engine.itemAtMut(m_selectedAnnotation);
    if (!item || item->tool != AnnotationTool::Text)
        return;
    if (item->text == text && item->color == m_activeColor && item->fontSize == m_fontSize)
        return;

    m_engine.snapshotForUndo();
    item->text = text;
    item->color = m_activeColor;
    item->fontSize = m_fontSize;
    m_committedDirty = true;
    m_annotationTextureDirty = true;
    emit selectedAnnotationChanged();
    emit historyChanged();
    update();
}

void CaptureCanvasItem::nudgeSelection(qreal dx, qreal dy, bool resizeMode) {
    if (!hasSelection())
        return;
    QRectF next = m_selectionRect;
    if (resizeMode) {
        next.setRight(std::clamp<qreal>(next.right() + dx, next.left() + 8.0, width()));
        next.setBottom(std::clamp<qreal>(next.bottom() + dy, next.top() + 8.0, height()));
    } else {
        next.translate(dx, dy);
        next = clampToBounds(next);
    }
    m_selectionRect = next;
    emit selectionChanged();
    update();
}

void CaptureCanvasItem::geometryChange(const QRectF& newGeometry, const QRectF& oldGeometry) {
    QQuickItem::geometryChange(newGeometry, oldGeometry);
    if (newGeometry.size() != oldGeometry.size()) {
        if (m_engine.count() > 0) {
            m_committedDirty = true;
            m_annotationTextureDirty = true;
        }
        update();
    }
}

void CaptureCanvasItem::ensureCommittedLayer() {
    if (m_engine.count() == 0) {
        m_committedLayer = QImage();
        m_committedDirty = false;
        return;
    }
    if (!m_committedDirty && !m_committedLayer.isNull())
        return;

    const int lw = std::max(1, static_cast<int>(std::ceil(width())));
    const int lh = std::max(1, static_cast<int>(std::ceil(height())));
    if (m_committedLayer.size() != QSize(lw, lh))
        m_committedLayer = QImage(lw, lh, QImage::Format_ARGB32_Premultiplied);
    m_committedLayer.fill(Qt::transparent);

    if (!m_snapshot.isNull()) {
        QPainter p(&m_committedLayer);
        m_engine.renderAll(p, m_snapshot, QSizeF(width(), height()), QPointF(0.0, 0.0), 1.0, 1.0);
        p.end();
    }
    m_committedDirty = false;
}

QImage CaptureCanvasItem::buildAnnotationUploadImage(QRectF* targetRect) {
    const QSizeF logicalSize(width(), height());
    const QRect canvasAligned(0, 0, std::max(1, static_cast<int>(std::ceil(width()))), std::max(1, static_cast<int>(std::ceil(height()))));

    if ((m_dragMode == DragMode::MovingAnnotation || m_dragMode == DragMode::ResizingAnnotation) && hasSelection()) {
        QRect subRect = m_selectionRect.toAlignedRect().intersected(canvasAligned);
        if (subRect.isEmpty())
            subRect = canvasAligned;
        QImage editBuf(subRect.size(), QImage::Format_ARGB32_Premultiplied);
        editBuf.fill(Qt::transparent);
        if (!m_snapshot.isNull()) {
            QPainter p(&editBuf);
            m_engine.renderAll(p, m_snapshot, logicalSize, QPointF(subRect.topLeft()), 1.0, 1.0);
            p.end();
        }
        *targetRect = QRectF(subRect);
        return editBuf;
    }

    ensureCommittedLayer();

    if (m_hasDraftItem && hasSelection()) {
        QRect subRect = m_selectionRect.toAlignedRect().intersected(canvasAligned);
        if (subRect.isEmpty())
            subRect = canvasAligned;
        QImage draftBuf(subRect.size(), QImage::Format_ARGB32_Premultiplied);
        draftBuf.fill(Qt::transparent);
        QPainter p(&draftBuf);
        if (m_engine.count() > 0 && !m_committedLayer.isNull())
            p.drawImage(QPoint(0, 0), m_committedLayer, subRect);
        AnnotationEngine::renderItem(
            p,
            m_draftItem,
            m_snapshot,
            logicalSize,
            QPointF(subRect.topLeft()),
            1.0,
            1.0);
        p.end();
        *targetRect = QRectF(subRect);
        return draftBuf;
    }

    if (m_hasDraftItem) {
        QImage fullBuf(canvasAligned.size(), QImage::Format_ARGB32_Premultiplied);
        fullBuf.fill(Qt::transparent);
        QPainter p(&fullBuf);
        if (!m_committedLayer.isNull())
            p.drawImage(QPoint(0, 0), m_committedLayer);
        AnnotationEngine::renderItem(p, m_draftItem, m_snapshot, logicalSize, QPointF(0.0, 0.0), 1.0, 1.0);
        p.end();
        *targetRect = QRectF(0.0, 0.0, width(), height());
        return fullBuf;
    }

    *targetRect = QRectF(0.0, 0.0, width(), height());
    return m_committedLayer;
}

QSGNode* CaptureCanvasItem::updatePaintNode(QSGNode* oldNode, UpdatePaintNodeData* /*data*/) {
    if (width() <= 0.0 || height() <= 0.0 || m_snapshot.isNull() || !window()) {
        delete oldNode;
        return nullptr;
    }

    auto* root = static_cast<CanvasRootNode*>(oldNode);
    if (!root)
        root = new CanvasRootNode();

    const QRectF bounds(0.0, 0.0, width(), height());

    // 1. Base screenshot GPU texture (uploaded strictly once per capture session)
    if (m_snapshotTextureDirty || !root->snapNode) {
        if (root->snapNode) {
            root->snapHolder->removeChildNode(root->snapNode);
            delete root->snapNode;
            root->snapNode = nullptr;
        }
        QSGTexture* snapTex = window()->createTextureFromImage(m_snapshot, QQuickWindow::TextureIsOpaque);
        if (snapTex) {
            auto* node = new QSGSimpleTextureNode();
            node->setFlag(QSGNode::OwnedByParent);
            node->setOwnsTexture(true);
            node->setFiltering(QSGTexture::Linear);
            node->setTexture(snapTex);
            node->setRect(bounds);
            root->snapHolder->appendChildNode(node);
            root->snapNode = node;
            ++m_snapshotUploads;
        }
        m_snapshotTextureDirty = false;
    } else {
        root->snapNode->setRect(bounds);
    }

    // 2. Annotation layer GPU texture (never uploaded during selection drag/move/resize)
    const bool hasAnnots = (m_engine.count() > 0 || m_hasDraftItem);
    const bool activeSel = hasSelection();
    if (!hasAnnots) {
        if (root->annotClipNode) {
            root->annotHolder->removeChildNode(root->annotClipNode);
            delete root->annotClipNode;
            root->annotClipNode = nullptr;
            root->annotTexNode = nullptr;
        }
        m_annotationTextureDirty = false;
    } else {
        if (!root->annotClipNode) {
            root->annotClipNode = new QSGClipNode();
            root->annotClipNode->setFlag(QSGNode::OwnedByParent);
            root->annotClipNode->setIsRectangular(true);
            root->annotHolder->appendChildNode(root->annotClipNode);
            m_annotationTextureDirty = true;
        }
        root->annotClipNode->setClipRect(activeSel ? m_selectionRect : bounds);

        if (m_annotationTextureDirty || !root->annotTexNode) {
            QRectF targetRect;
            const QImage uploadImg = buildAnnotationUploadImage(&targetRect);
            if (!uploadImg.isNull()) {
                if (root->annotTexNode) {
                    root->annotClipNode->removeChildNode(root->annotTexNode);
                    delete root->annotTexNode;
                    root->annotTexNode = nullptr;
                }
                QSGTexture* annotTex = window()->createTextureFromImage(uploadImg, QQuickWindow::TextureHasAlphaChannel);
                if (annotTex) {
                    auto* node = new QSGSimpleTextureNode();
                    node->setFlag(QSGNode::OwnedByParent);
                    node->setOwnsTexture(true);
                    node->setFiltering(QSGTexture::Linear);
                    node->setTexture(annotTex);
                    node->setRect(targetRect);
                    root->annotClipNode->appendChildNode(node);
                    root->annotTexNode = node;
                    ++m_annotationUploads;
                }
            }
            m_annotationTextureDirty = false;
        }
    }

    // 3. GPU scrim quads around active selection or hovered window
    const int alpha = static_cast<int>(std::round(std::clamp<qreal>(m_scrimOpacity, 0.1, 0.9) * 255.0));
    const QColor scrimColor(12, 10, 14, alpha);
    const QRectF hole = activeSel
        ? m_selectionRect
        : (!m_hoveredWindowRect.isEmpty() ? m_hoveredWindowRect : QRectF());

    if (hole.isEmpty()) {
        root->scrimNodes[0]->setRect(bounds);
        root->scrimNodes[0]->setColor(scrimColor);
        for (int i = 1; i < 4; ++i)
            root->scrimNodes[i]->setRect(QRectF());
    } else {
        const qreal l = hole.left();
        const qreal r = hole.right();
        const qreal t = hole.top();
        const qreal b = hole.bottom();
        root->scrimNodes[0]->setRect(t > 0.0 ? QRectF(0.0, 0.0, bounds.width(), t) : QRectF());
        root->scrimNodes[1]->setRect(b < bounds.height() ? QRectF(0.0, b, bounds.width(), bounds.height() - b) : QRectF());
        root->scrimNodes[2]->setRect(l > 0.0 && b > t ? QRectF(0.0, t, l, b - t) : QRectF());
        root->scrimNodes[3]->setRect(r < bounds.width() && b > t ? QRectF(r, t, bounds.width() - r, b - t) : QRectF());
        for (auto* n : root->scrimNodes)
            n->setColor(scrimColor);
    }

    // 4. Hover tint and GPU crisp selection/hover borders
    if (activeSel) {
        root->hoverTintNode->setRect(QRectF());
        setHollowBoxRects(root->borderNodes, m_selectionRect, 2.0, m_accentColor);
    } else if (!m_hoveredWindowRect.isEmpty()) {
        QColor tint = m_accentColor;
        tint.setAlpha(24);
        root->hoverTintNode->setRect(m_hoveredWindowRect);
        root->hoverTintNode->setColor(tint);
        setHollowBoxRects(root->borderNodes, m_hoveredWindowRect, 2.5, m_accentColor);
    } else {
        root->hoverTintNode->setRect(QRectF());
        setHollowBoxRects(root->borderNodes, QRectF(), 0.0, m_accentColor);
    }

    return root;
}

QRectF CaptureCanvasItem::clampToBounds(const QRectF& r) const {
    const qreal w = std::min(r.width(), width());
    const qreal h = std::min(r.height(), height());
    const qreal x = std::clamp<qreal>(r.x(), 0.0, std::max<qreal>(0.0, width() - w));
    const qreal y = std::clamp<qreal>(r.y(), 0.0, std::max<qreal>(0.0, height() - h));
    return QRectF(x, y, w, h);
}

QPointF CaptureCanvasItem::clampPoint(const QPointF& p) const {
    return QPointF(
        std::clamp<qreal>(p.x(), 0.0, std::max<qreal>(0.0, width())),
        std::clamp<qreal>(p.y(), 0.0, std::max<qreal>(0.0, height())));
}

CaptureCanvasItem::HandlePos CaptureCanvasItem::hitTestHandle(const QPointF& pos) const {
    if (!hasSelection())
        return HandleNone;

    for (const auto& [hPos, pt] : handlePointsForRect(m_selectionRect)) {
        if (std::hypot(pos.x() - pt.x(), pos.y() - pt.y()) <= kHandleHitRadius)
            return hPos;
    }
    if (m_activeTool == AnnotationTool::Select && m_selectionRect.contains(pos))
        return HandleMoveBody;
    return HandleNone;
}

void CaptureCanvasItem::updateCursorSample(const QPointF& pos, bool inside) {
    const QPointF clamped = clampPoint(pos);
    QColor nextColor = m_cursorColor;
    if (!m_snapshot.isNull() && width() > 0.0 && height() > 0.0) {
        const int px = std::clamp(
            static_cast<int>(std::floor(clamped.x() * m_snapshot.width() / width())),
            0,
            m_snapshot.width() - 1);
        const int py = std::clamp(
            static_cast<int>(std::floor(clamped.y() * m_snapshot.height() / height())),
            0,
            m_snapshot.height() - 1);
        nextColor = m_snapshot.pixelColor(px, py);
    }
    if (clamped == m_cursorPos && inside == m_cursorInside && nextColor == m_cursorColor)
        return;
    m_cursorPos = clamped;
    m_cursorInside = inside;
    m_cursorColor = nextColor;
    emit cursorChanged();
}

void CaptureCanvasItem::updateHoverCursorAndWindow(const QPointF& pos) {
    if (hasSelection()) {
        if (!m_hoveredWindowRect.isEmpty()) {
            m_hoveredWindowRect = QRectF();
            emit hoveredWindowChanged();
            update();
        }
        const HandlePos h = hitTestHandle(pos);
        if (h >= HandleTopLeft && h <= HandleLeft) {
            applyCursorShape(cursorForHandle(h));
        } else if (hitTestAnnotationHandle(pos) >= 0) {
            applyCursorShape(Qt::CrossCursor);
        } else if (m_selectionRect.contains(pos) && m_activeTool == AnnotationTool::Select) {
            const int hitIdx = m_engine.hitTestTopmost(pos);
            applyCursorShape(hitIdx >= 0 ? Qt::OpenHandCursor : Qt::SizeAllCursor);
        } else if (m_selectionRect.contains(pos) && m_activeTool != AnnotationTool::Select) {
            applyCursorShape(m_activeTool == AnnotationTool::Text ? Qt::IBeamCursor : Qt::CrossCursor);
        } else {
            applyCursorShape(Qt::ArrowCursor);
        }
        return;
    }

    applyCursorShape(Qt::CrossCursor);
    QRectF match;
    qreal bestArea = 1e18;
    const QRectF bounds(0.0, 0.0, width(), height());
    for (const QRectF& winR : m_windowRects) {
        const QRectF clipped = winR.intersected(bounds);
        if (clipped.width() >= 16.0 && clipped.height() >= 16.0 && clipped.contains(pos)) {
            const qreal area = clipped.width() * clipped.height();
            if (area < bestArea) {
                bestArea = area;
                match = clipped;
            }
        }
    }

    if (match != m_hoveredWindowRect) {
        m_hoveredWindowRect = match;
        emit hoveredWindowChanged();
        update();
    }
}

void CaptureCanvasItem::hoverEnterEvent(QHoverEvent* event) {
    updateCursorSample(event->position(), true);
    updateHoverCursorAndWindow(event->position());
    QQuickItem::hoverEnterEvent(event);
}

void CaptureCanvasItem::hoverMoveEvent(QHoverEvent* event) {
    updateCursorSample(event->position(), true);
    updateHoverCursorAndWindow(event->position());
    QQuickItem::hoverMoveEvent(event);
}

void CaptureCanvasItem::hoverLeaveEvent(QHoverEvent* event) {
    updateCursorSample(m_cursorPos, false);
    QQuickItem::hoverLeaveEvent(event);
}

void CaptureCanvasItem::mousePressEvent(QMouseEvent* event) {
    if (event->button() == Qt::RightButton) {
        if (hasSelectedAnnotation()) {
            clearAnnotationSelection();
        } else if (hasSelection()) {
            clearSelection();
        } else {
            emit cancelled();
        }
        event->accept();
        return;
    }

    if (event->button() != Qt::LeftButton) {
        QQuickItem::mousePressEvent(event);
        return;
    }

    const QPointF pos = clampPoint(event->position());
    updateCursorSample(pos, true);
    m_pressPos = pos;
    m_movedDuringPress = false;
    m_dragEventCount = 0;
    m_dragEventUsTotal = 0.0;

    if (!hasSelection()) {
        m_dragMode = DragMode::Selecting;
        m_pressSelection = QRectF();
        m_interacting = true;
        emit interactingChanged();
        event->accept();
        return;
    }

    const HandlePos handle = hitTestHandle(pos);
    if (handle >= HandleTopLeft && handle <= HandleLeft) {
        m_dragMode = DragMode::ResizingSelection;
        m_resizeHandle = handle;
        m_pressSelection = m_selectionRect;
        m_interacting = true;
        emit interactingChanged();
        event->accept();
        return;
    }

    const int annotHandle = hitTestAnnotationHandle(pos);
    if (annotHandle >= 0 && hasSelectedAnnotation()) {
        m_dragMode = DragMode::ResizingAnnotation;
        m_annotHandleIndex = annotHandle;
        m_pressAnnotItem = *m_engine.itemAt(m_selectedAnnotation);
        m_annotDragSnapshotTaken = false;
        m_interacting = true;
        emit interactingChanged();
        event->accept();
        return;
    }

    if (m_activeTool == AnnotationTool::Select && m_selectionRect.contains(pos)) {
        const int hitIdx = m_engine.hitTestTopmost(pos);
        if (hitIdx >= 0) {
            selectAnnotation(hitIdx);
            m_dragMode = DragMode::MovingAnnotation;
            m_pressAnnotItem = *m_engine.itemAt(hitIdx);
            m_annotDragSnapshotTaken = false;
            m_interacting = true;
            applyCursorShape(Qt::ClosedHandCursor);
            emit interactingChanged();
            event->accept();
            return;
        }
        clearAnnotationSelection();
        m_dragMode = DragMode::MovingSelection;
        m_pressSelection = m_selectionRect;
        m_interacting = true;
        emit interactingChanged();
        event->accept();
        return;
    }

    if (m_activeTool != AnnotationTool::Select && m_selectionRect.contains(pos)) {
        const int hitIdx = m_engine.hitTestTopmost(pos);
        if (hitIdx >= 0 && m_activeTool == AnnotationTool::Text
            && m_engine.itemAt(hitIdx)->tool == AnnotationTool::Text) {
            selectAnnotation(hitIdx);
            m_dragMode = DragMode::MovingAnnotation;
            m_pressAnnotItem = *m_engine.itemAt(hitIdx);
            m_annotDragSnapshotTaken = false;
            m_interacting = true;
            emit interactingChanged();
            event->accept();
            return;
        }

        clearAnnotationSelection();

        if (m_activeTool == AnnotationTool::Text) {
            emit textEditRequested(pos.x(), pos.y());
            event->accept();
            return;
        }
        if (m_activeTool == AnnotationTool::Counter) {
            AnnotationItem counter;
            counter.tool = AnnotationTool::Counter;
            counter.color = m_activeColor;
            counter.strokeWidth = m_strokeWidth;
            counter.start = pos;
            counter.counterNumber = m_engine.nextCounterNumber();
            m_engine.push(counter);
            m_committedDirty = true;
            m_annotationTextureDirty = true;
            selectAnnotation(m_engine.count() - 1);
            emit historyChanged();
            update();
            event->accept();
            return;
        }

        m_dragMode = DragMode::DrawingAnnotation;
        m_draftItem = AnnotationItem{};
        m_draftItem.tool = m_activeTool;
        m_draftItem.color = m_activeColor;
        m_draftItem.strokeWidth = m_strokeWidth;
        m_draftItem.fontSize = m_fontSize;
        m_draftItem.start = pos;
        m_draftItem.end = pos;
        if (m_activeTool == AnnotationTool::Pencil || m_activeTool == AnnotationTool::Marker)
            m_draftItem.points.append(pos);
        m_hasDraftItem = true;
        m_annotationTextureDirty = true;
        m_interacting = true;
        emit interactingChanged();
        update();
        event->accept();
        return;
    }

    // Clicked outside selection with Select tool -> start new selection
    if (m_activeTool == AnnotationTool::Select && !m_selectionRect.contains(pos)) {
        m_selectionRect = QRectF();
        m_engine.clear();
        m_selectedAnnotation = -1;
        m_annotHandleIndex = -1;
        m_committedDirty = false;
        m_annotationTextureDirty = false;
        m_committedLayer = QImage();
        emit selectedAnnotationChanged();
        emit historyChanged();
        emit selectionChanged();
        update();

        m_dragMode = DragMode::Selecting;
        m_interacting = true;
        emit interactingChanged();
    }
    event->accept();
}

void CaptureCanvasItem::mouseMoveEvent(QMouseEvent* event) {
    if (m_dragMode == DragMode::None) {
        updateCursorSample(event->position(), true);
        return;
    }

    const auto t0 = std::chrono::steady_clock::now();
    const QPointF pos = clampPoint(event->position());
    updateCursorSample(pos, true);

    if (!m_movedDuringPress && std::hypot(pos.x() - m_pressPos.x(), pos.y() - m_pressPos.y()) >= 3.0)
        m_movedDuringPress = true;

    if (m_dragMode == DragMode::Selecting) {
        if (!m_movedDuringPress)
            return;
        if (!m_hoveredWindowRect.isEmpty()) {
            m_hoveredWindowRect = QRectF();
            emit hoveredWindowChanged();
        }
        QRectF next = QRectF(m_pressPos, pos).normalized();
        if (event->modifiers() & Qt::ShiftModifier) {
            const qreal side = std::max(next.width(), next.height());
            next = QRectF(
                m_pressPos.x() <= pos.x() ? m_pressPos.x() : m_pressPos.x() - side,
                m_pressPos.y() <= pos.y() ? m_pressPos.y() : m_pressPos.y() - side,
                side,
                side).intersected(QRectF(0.0, 0.0, width(), height()));
        }
        m_selectionRect = next;
        emit selectionChanged();
        update();
    } else if (m_dragMode == DragMode::MovingSelection) {
        const QPointF delta = pos - m_pressPos;
        m_selectionRect = clampToBounds(m_pressSelection.translated(delta));
        emit selectionChanged();
        update();
    } else if (m_dragMode == DragMode::ResizingSelection) {
        qreal l = m_pressSelection.left();
        qreal r = m_pressSelection.right();
        qreal t = m_pressSelection.top();
        qreal b = m_pressSelection.bottom();
        constexpr qreal minSize = 8.0;

        switch (m_resizeHandle) {
        case HandleTopLeft:
            l = std::min(pos.x(), r - minSize);
            t = std::min(pos.y(), b - minSize);
            break;
        case HandleTop:
            t = std::min(pos.y(), b - minSize);
            break;
        case HandleTopRight:
            r = std::max(pos.x(), l + minSize);
            t = std::min(pos.y(), b - minSize);
            break;
        case HandleRight:
            r = std::max(pos.x(), l + minSize);
            break;
        case HandleBottomRight:
            r = std::max(pos.x(), l + minSize);
            b = std::max(pos.y(), t + minSize);
            break;
        case HandleBottom:
            b = std::max(pos.y(), t + minSize);
            break;
        case HandleBottomLeft:
            l = std::min(pos.x(), r - minSize);
            b = std::max(pos.y(), t + minSize);
            break;
        case HandleLeft:
            l = std::min(pos.x(), r - minSize);
            break;
        default:
            break;
        }
        m_selectionRect = QRectF(QPointF(l, t), QPointF(r, b));
        emit selectionChanged();
        update();
    } else if (m_dragMode == DragMode::MovingAnnotation && hasSelectedAnnotation()) {
        if (!m_annotDragSnapshotTaken) {
            m_engine.snapshotForUndo();
            m_annotDragSnapshotTaken = true;
            emit historyChanged();
        }
        AnnotationItem updated = m_pressAnnotItem;
        AnnotationEngine::translateItem(updated, pos - m_pressPos);
        m_engine.setItem(m_selectedAnnotation, updated, false);
        m_committedDirty = true;
        m_annotationTextureDirty = true;
        emit selectedAnnotationChanged();
        update();
    } else if (m_dragMode == DragMode::ResizingAnnotation && hasSelectedAnnotation()) {
        if (!m_annotDragSnapshotTaken) {
            m_engine.snapshotForUndo();
            m_annotDragSnapshotTaken = true;
            emit historyChanged();
        }
        AnnotationItem updated = m_pressAnnotItem;
        AnnotationEngine::resizeItemHandle(
            updated,
            m_annotHandleIndex,
            pos,
            (event->modifiers() & Qt::ShiftModifier) != 0);
        m_engine.setItem(m_selectedAnnotation, updated, false);
        m_committedDirty = true;
        m_annotationTextureDirty = true;
        emit selectedAnnotationChanged();
        update();
    } else if (m_dragMode == DragMode::DrawingAnnotation && m_hasDraftItem) {
        if (m_draftItem.tool == AnnotationTool::Pencil || m_draftItem.tool == AnnotationTool::Marker) {
            if (m_draftItem.points.isEmpty() || std::hypot(pos.x() - m_draftItem.points.last().x(), pos.y() - m_draftItem.points.last().y()) >= 1.5)
                m_draftItem.points.append(pos);
        } else {
            m_draftItem.end = pos;
            AnnotationEngine::snapPoints(
                m_draftItem.tool,
                m_draftItem.start,
                m_draftItem.end,
                (event->modifiers() & Qt::ShiftModifier) != 0);
        }
        m_annotationTextureDirty = true;
        update();
    }

    const auto t1 = std::chrono::steady_clock::now();
    ++m_dragEventCount;
    m_dragEventUsTotal += std::chrono::duration<double, std::micro>(t1 - t0).count();
}

void CaptureCanvasItem::mouseReleaseEvent(QMouseEvent* event) {
    if (event->button() != Qt::LeftButton || m_dragMode == DragMode::None) {
        QQuickItem::mouseReleaseEvent(event);
        return;
    }

    const DragMode finishedMode = m_dragMode;
    if (m_dragMode == DragMode::Selecting && !m_movedDuringPress && !m_hoveredWindowRect.isEmpty()) {
        m_selectionRect = m_hoveredWindowRect;
        m_hoveredWindowRect = QRectF();
        emit hoveredWindowChanged();
        emit selectionChanged();
    } else if (m_dragMode == DragMode::DrawingAnnotation && m_hasDraftItem) {
        const bool isFreehand = (m_draftItem.tool == AnnotationTool::Pencil || m_draftItem.tool == AnnotationTool::Marker);
        const bool validShape = isFreehand
            ? !m_draftItem.points.isEmpty()
            : (std::hypot(m_draftItem.end.x() - m_draftItem.start.x(), m_draftItem.end.y() - m_draftItem.start.y()) >= 2.0);
        m_hasDraftItem = false;
        if (validShape) {
            m_engine.push(m_draftItem);
            m_committedDirty = true;
            m_annotationTextureDirty = true;
            selectAnnotation(m_engine.count() - 1);
            emit historyChanged();
        } else {
            m_annotationTextureDirty = true;
        }
    } else if (m_dragMode == DragMode::MovingAnnotation || m_dragMode == DragMode::ResizingAnnotation) {
        if (m_annotDragSnapshotTaken) {
            m_committedDirty = true;
            m_annotationTextureDirty = true;
        }
    }

    if (qEnvironmentVariableIntValue("VEYRA_CAPTURE_TIMING_LOG") == 1
        && (finishedMode == DragMode::Selecting || finishedMode == DragMode::MovingSelection || finishedMode == DragMode::ResizingSelection)
        && m_dragEventCount > 0) {
        std::fprintf(
            stderr,
            "[veyra-capture drag] events=%d snap_uploads=%d annot_uploads=%d avg_event_us=%.1f\n",
            m_dragEventCount,
            m_snapshotUploads,
            m_annotationUploads,
            m_dragEventUsTotal / m_dragEventCount);
        std::fflush(stderr);
    }

    m_dragMode = DragMode::None;
    m_resizeHandle = HandleNone;
    m_annotHandleIndex = -1;
    m_annotDragSnapshotTaken = false;
    if (m_interacting) {
        m_interacting = false;
        emit interactingChanged();
    }
    update();
    updateHoverCursorAndWindow(event->position());
    event->accept();
}

void CaptureCanvasItem::mouseDoubleClickEvent(QMouseEvent* event) {
    if (event->button() == Qt::LeftButton && hasSelection() && m_selectionRect.contains(event->position())) {
        const int hitIdx = m_engine.hitTestTopmost(event->position());
        if (hitIdx >= 0) {
            const AnnotationItem* item = m_engine.itemAt(hitIdx);
            if (item && item->tool == AnnotationTool::Text) {
                selectAnnotation(hitIdx);
                emit textReeditRequested(hitIdx, item->start.x(), item->start.y(), item->text);
                event->accept();
                return;
            }
        }
        if (m_activeTool == AnnotationTool::Select) {
            emit doubleClickedCopy();
            event->accept();
            return;
        }
    }
    QQuickItem::mouseDoubleClickEvent(event);
}

void CaptureCanvasItem::wheelEvent(QWheelEvent* event) {
    const int delta = event->angleDelta().y();
    if (delta != 0) {
        const bool editingOrTextTool = (m_activeTool == AnnotationTool::Text)
            || (selectedAnnotationTool() == static_cast<int>(AnnotationTool::Text));
        if (editingOrTextTool)
            setFontSize(m_fontSize + (delta > 0 ? 2 : -2));
        else
            setStrokeWidth(m_strokeWidth + (delta > 0 ? 1 : -1));
        event->accept();
        return;
    }
    QQuickItem::wheelEvent(event);
}

// ---------------------------------------------------------------------------
// LoupePreviewItem (GPU Scene Graph)
// ---------------------------------------------------------------------------

LoupePreviewItem::LoupePreviewItem(QQuickItem* parent)
    : QQuickItem(parent) {
    setFlag(ItemHasContents, true);
}

void LoupePreviewItem::setCanvas(QObject* canvasObj) {
    auto* next = qobject_cast<CaptureCanvasItem*>(canvasObj);
    if (m_canvas == next)
        return;
    if (m_canvas)
        disconnect(m_canvas, nullptr, this, nullptr);
    m_canvas = next;
    m_snapshotTextureDirty = true;
    if (m_canvas) {
        connect(m_canvas, &CaptureCanvasItem::snapshotChanged, this, [this]() {
            m_snapshotTextureDirty = true;
            update();
        });
    }
    emit canvasChanged();
    update();
}

void LoupePreviewItem::setCursorPos(const QPointF& pos) {
    if (m_cursorPos == pos)
        return;
    m_cursorPos = pos;
    emit cursorPosChanged();
    update();
}

void LoupePreviewItem::setZoomFactor(int zoom) {
    const int next = std::clamp(zoom, 2, 12);
    if (m_zoomFactor == next)
        return;
    m_zoomFactor = next;
    emit zoomFactorChanged();
    update();
}

void LoupePreviewItem::setAccentColor(const QColor& c) {
    if (!c.isValid() || m_accentColor == c)
        return;
    m_accentColor = c;
    emit accentColorChanged();
    update();
}

QSGNode* LoupePreviewItem::updatePaintNode(QSGNode* oldNode, UpdatePaintNodeData* /*data*/) {
    if (width() <= 0.0 || height() <= 0.0 || !window()) {
        delete oldNode;
        return nullptr;
    }

    auto* root = static_cast<LoupeRootNode*>(oldNode);
    if (!root)
        root = new LoupeRootNode();

    root->setRect(boundingRect());
    root->setColor(QColor(QStringLiteral("#130c0e")));

    if (!m_canvas || m_canvas->snapshot().isNull()
        || m_canvas->width() <= 0.0 || m_canvas->height() <= 0.0) {
        if (root->texNode) {
            root->texHolder->removeChildNode(root->texNode);
            delete root->texNode;
            root->texNode = nullptr;
        }
        root->hLine->setRect(QRectF());
        root->vLine->setRect(QRectF());
        setHollowBoxRects(root->boxEdges, QRectF(), 0.0, m_accentColor);
        return root;
    }

    const QImage& snap = m_canvas->snapshot();
    if (m_snapshotTextureDirty || !root->texNode) {
        if (root->texNode) {
            root->texHolder->removeChildNode(root->texNode);
            delete root->texNode;
            root->texNode = nullptr;
        }
        QSGTexture* tex = window()->createTextureFromImage(snap, QQuickWindow::TextureIsOpaque);
        if (tex) {
            auto* node = new QSGSimpleTextureNode();
            node->setFlag(QSGNode::OwnedByParent);
            node->setOwnsTexture(true);
            node->setFiltering(QSGTexture::Nearest);
            node->setTexture(tex);
            root->texHolder->appendChildNode(node);
            root->texNode = node;
        }
        m_snapshotTextureDirty = false;
    }

    const qreal sx = snap.width() / m_canvas->width();
    const qreal sy = snap.height() / m_canvas->height();
    const int cx = std::clamp(static_cast<int>(std::floor(m_cursorPos.x() * sx)), 0, snap.width() - 1);
    const int cy = std::clamp(static_cast<int>(std::floor(m_cursorPos.y() * sy)), 0, snap.height() - 1);

    const int sampleW = std::max(7, static_cast<int>(std::ceil(width() / m_zoomFactor)));
    const int sampleH = std::max(7, static_cast<int>(std::ceil(height() / m_zoomFactor)));
    const int halfW = sampleW / 2;
    const int halfH = sampleH / 2;

    const QRect srcRect(cx - halfW, cy - halfH, sampleW, sampleH);
    const QRect validSrc = srcRect.intersected(snap.rect());
    const qreal pxW = width() / sampleW;
    const qreal pxH = height() / sampleH;

    if (root->texNode) {
        if (validSrc.isEmpty()) {
            root->texNode->setRect(QRectF());
        } else {
            const QRectF dstRect(
                (validSrc.left() - srcRect.left()) * pxW,
                (validSrc.top() - srcRect.top()) * pxH,
                validSrc.width() * pxW,
                validSrc.height() * pxH);
            root->texNode->setSourceRect(QRectF(validSrc));
            root->texNode->setRect(dstRect);
        }
    }

    const QRectF centerPx(halfW * pxW, halfH * pxH, pxW, pxH);
    const QColor crosshairColor(255, 255, 255, 70);
    root->hLine->setRect(QRectF(0.0, centerPx.center().y() - 0.5, width(), 1.0));
    root->hLine->setColor(crosshairColor);
    root->vLine->setRect(QRectF(centerPx.center().x() - 0.5, 0.0, 1.0, height()));
    root->vLine->setColor(crosshairColor);
    setHollowBoxRects(root->boxEdges, centerPx, 2.0, m_accentColor);

    return root;
}

} // namespace veyra::capture
