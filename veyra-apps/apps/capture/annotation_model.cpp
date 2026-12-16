// SPDX-License-Identifier: MIT
#include "annotation_model.hpp"

#include <QFont>
#include <QFontMetricsF>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPolygonF>
#include <QRgb>

#include <algorithm>
#include <cmath>
#include <vector>

namespace veyra::capture {

namespace {

QRectF normalizedRect(const QPointF& a, const QPointF& b) {
    return QRectF(a, b).normalized();
}

qreal distanceToSegment(const QPointF& p, const QPointF& a, const QPointF& b) {
    const QPointF ab = b - a;
    const qreal lenSq = ab.x() * ab.x() + ab.y() * ab.y();
    if (lenSq <= 1e-6)
        return std::hypot(p.x() - a.x(), p.y() - a.y());
    const qreal t = std::clamp<qreal>(((p.x() - a.x()) * ab.x() + (p.y() - a.y()) * ab.y()) / lenSq, 0.0, 1.0);
    const QPointF proj = a + ab * t;
    return std::hypot(p.x() - proj.x(), p.y() - proj.y());
}

constexpr int kMaxUndoHistory = 64;

QImage fastBoxBlur(const QImage& src, int radius) {
    const int r = std::clamp(radius, 2, 24);
    const QImage rgb = (src.format() == QImage::Format_RGB32 || src.format() == QImage::Format_ARGB32)
        ? src
        : src.convertToFormat(QImage::Format_RGB32);
    const int w = rgb.width();
    const int h = rgb.height();
    if (w <= 1 || h <= 1)
        return rgb;

    QImage horiz(w, h, QImage::Format_RGB32);
    QImage out(w, h, QImage::Format_RGB32);

    auto pass = [&](const QImage& in, QImage& dst, bool horizontal) {
        const int outer = horizontal ? h : w;
        const int inner = horizontal ? w : h;
        const int win = r * 2 + 1;
        for (int o = 0; o < outer; ++o) {
            std::vector<int> accR(inner + 1, 0);
            std::vector<int> accG(inner + 1, 0);
            std::vector<int> accB(inner + 1, 0);
            for (int i = 0; i < inner; ++i) {
                const QRgb px = horizontal
                    ? reinterpret_cast<const QRgb*>(in.constScanLine(o))[i]
                    : reinterpret_cast<const QRgb*>(in.constScanLine(i))[o];
                accR[i + 1] = accR[i] + qRed(px);
                accG[i + 1] = accG[i] + qGreen(px);
                accB[i + 1] = accB[i] + qBlue(px);
            }
            for (int i = 0; i < inner; ++i) {
                const int lo = std::max(0, i - r);
                const int hi = std::min(inner - 1, i + r);
                const int count = std::max(1, hi - lo + 1);
                const int rVal = (accR[hi + 1] - accR[lo]) / count;
                const int gVal = (accG[hi + 1] - accG[lo]) / count;
                const int bVal = (accB[hi + 1] - accB[lo]) / count;
                const QRgb px = qRgb(rVal, gVal, bVal);
                Q_UNUSED(win);
                if (horizontal)
                    reinterpret_cast<QRgb*>(dst.scanLine(o))[i] = px;
                else
                    reinterpret_cast<QRgb*>(dst.scanLine(i))[o] = px;
            }
        }
    };

    pass(rgb, horiz, true);
    pass(horiz, out, false);
    pass(out, horiz, true);
    pass(horiz, out, false);
    return out;
}

QImage pixelateRegion(const QImage& src, int blockSize) {
    const int bs = std::clamp(blockSize, 4, 48);
    const QImage rgb = (src.format() == QImage::Format_RGB32 || src.format() == QImage::Format_ARGB32)
        ? src
        : src.convertToFormat(QImage::Format_RGB32);
    const int w = rgb.width();
    const int h = rgb.height();
    QImage out(w, h, QImage::Format_RGB32);

    for (int by = 0; by < h; by += bs) {
        const int yEnd = std::min(h, by + bs);
        for (int bx = 0; bx < w; bx += bs) {
            const int xEnd = std::min(w, bx + bs);
            long sumR = 0;
            long sumG = 0;
            long sumB = 0;
            long count = 0;
            for (int y = by; y < yEnd; ++y) {
                const auto* row = reinterpret_cast<const QRgb*>(rgb.constScanLine(y));
                for (int x = bx; x < xEnd; ++x) {
                    const QRgb px = row[x];
                    sumR += qRed(px);
                    sumG += qGreen(px);
                    sumB += qBlue(px);
                    ++count;
                }
            }
            const QRgb avg = count > 0
                ? qRgb(static_cast<int>(sumR / count),
                       static_cast<int>(sumG / count),
                       static_cast<int>(sumB / count))
                : qRgb(0, 0, 0);
            for (int y = by; y < yEnd; ++y) {
                auto* row = reinterpret_cast<QRgb*>(out.scanLine(y));
                for (int x = bx; x < xEnd; ++x)
                    row[x] = avg;
            }
        }
    }
    return out;
}

QImage invertRegion(const QImage& src) {
    QImage out = (src.format() == QImage::Format_RGB32 || src.format() == QImage::Format_ARGB32)
        ? src.copy()
        : src.convertToFormat(QImage::Format_RGB32);
    out.invertPixels(QImage::InvertRgb);
    return out;
}

} // namespace

void AnnotationEngine::clear() {
    m_items.clear();
    m_undoHistory.clear();
    m_redoHistory.clear();
}

void AnnotationEngine::snapshotForUndo() {
    m_undoHistory.append(m_items);
    if (m_undoHistory.size() > kMaxUndoHistory)
        m_undoHistory.removeFirst();
    m_redoHistory.clear();
}

void AnnotationEngine::push(const AnnotationItem& item) {
    snapshotForUndo();
    m_items.append(item);
}

bool AnnotationEngine::setItem(int index, const AnnotationItem& item, bool recordUndo) {
    if (index < 0 || index >= m_items.size())
        return false;
    if (recordUndo)
        snapshotForUndo();
    m_items[index] = item;
    return true;
}

bool AnnotationEngine::removeAt(int index) {
    if (index < 0 || index >= m_items.size())
        return false;
    snapshotForUndo();
    m_items.removeAt(index);
    return true;
}

bool AnnotationEngine::undo() {
    if (m_undoHistory.isEmpty())
        return false;
    m_redoHistory.append(m_items);
    m_items = m_undoHistory.takeLast();
    return true;
}

bool AnnotationEngine::redo() {
    if (m_redoHistory.isEmpty())
        return false;
    m_undoHistory.append(m_items);
    m_items = m_redoHistory.takeLast();
    return true;
}

const AnnotationItem* AnnotationEngine::itemAt(int index) const {
    if (index < 0 || index >= m_items.size())
        return nullptr;
    return &m_items[index];
}

AnnotationItem* AnnotationEngine::itemAtMut(int index) {
    if (index < 0 || index >= m_items.size())
        return nullptr;
    return &m_items[index];
}

int AnnotationEngine::nextCounterNumber() const {
    int maxVal = 0;
    for (const AnnotationItem& item : m_items) {
        if (item.tool == AnnotationTool::Counter)
            maxVal = std::max(maxVal, item.counterNumber);
    }
    return maxVal + 1;
}

void AnnotationEngine::snapPoints(AnnotationTool tool, QPointF& start, QPointF& end, bool shiftHeld) {
    if (!shiftHeld)
        return;

    const qreal dx = end.x() - start.x();
    const qreal dy = end.y() - start.y();
    if (tool == AnnotationTool::Rectangle || tool == AnnotationTool::FilledRect || tool == AnnotationTool::Circle) {
        const qreal side = std::max(std::abs(dx), std::abs(dy));
        end.setX(start.x() + (dx < 0 ? -side : side));
        end.setY(start.y() + (dy < 0 ? -side : side));
    } else if (tool == AnnotationTool::Line || tool == AnnotationTool::Arrow) {
        const qreal len = std::hypot(dx, dy);
        if (len < 1.0)
            return;
        const qreal step = 3.14159265358979323846 / 4.0;
        const qreal snappedAngle = std::round(std::atan2(dy, dx) / step) * step;
        end.setX(start.x() + len * std::cos(snappedAngle));
        end.setY(start.y() + len * std::sin(snappedAngle));
    }
}

QRectF AnnotationEngine::itemSelectionRect(const AnnotationItem& item) {
    if (item.tool == AnnotationTool::Pencil || item.tool == AnnotationTool::Marker) {
        if (item.points.isEmpty())
            return {};
        qreal minX = item.points.first().x();
        qreal maxX = minX;
        qreal minY = item.points.first().y();
        qreal maxY = minY;
        for (const QPointF& pt : item.points) {
            minX = std::min(minX, pt.x());
            maxX = std::max(maxX, pt.x());
            minY = std::min(minY, pt.y());
            maxY = std::max(maxY, pt.y());
        }
        return QRectF(minX, minY, std::max<qreal>(8.0, maxX - minX), std::max<qreal>(8.0, maxY - minY));
    }
    if (item.tool == AnnotationTool::Counter) {
        const qreal r = std::clamp(12.0 + item.strokeWidth * 1.4, 13.0, 28.0);
        return QRectF(item.start.x() - r, item.start.y() - r, r * 2.0, r * 2.0);
    }
    if (item.tool == AnnotationTool::Text) {
        QFont f(QStringLiteral("Noto Sans"));
        f.setPixelSize(std::max(10, item.fontSize));
        f.setWeight(QFont::DemiBold);
        QFontMetricsF fm(f);
        const QStringList lines = item.text.split(QLatin1Char('\n'));
        qreal maxW = 24.0;
        for (const QString& ln : lines)
            maxW = std::max(maxW, fm.horizontalAdvance(ln));
        const qreal totalH = std::max<qreal>(fm.height(), lines.size() * fm.lineSpacing());
        return QRectF(item.start.x(), item.start.y(), maxW, totalH);
    }
    return normalizedRect(item.start, item.end);
}

QRectF AnnotationEngine::itemBoundingRect(const AnnotationItem& item) {
    const qreal pad = std::max<qreal>(18.0, item.strokeWidth * 4.0 + 14.0);
    const QRectF base = itemSelectionRect(item);
    if (item.tool == AnnotationTool::Text)
        return base.adjusted(-8.0, -8.0, 12.0, 12.0);
    return base.adjusted(-pad, -pad, pad, pad);
}

bool AnnotationEngine::hitTestItem(const AnnotationItem& item, const QPointF& logicalPos, qreal tolerance) {
    const qreal tol = std::max<qreal>(tolerance, item.strokeWidth * 0.6 + 5.0);
    switch (item.tool) {
    case AnnotationTool::Select:
        return false;
    case AnnotationTool::Pencil:
    case AnnotationTool::Marker: {
        if (item.points.isEmpty())
            return false;
        const qreal effTol = item.tool == AnnotationTool::Marker
            ? std::max<qreal>(tol, item.strokeWidth * 1.9 + 6.0)
            : tol;
        if (item.points.size() == 1)
            return std::hypot(logicalPos.x() - item.points.first().x(), logicalPos.y() - item.points.first().y()) <= effTol;
        for (int i = 0; i + 1 < item.points.size(); ++i) {
            if (distanceToSegment(logicalPos, item.points[i], item.points[i + 1]) <= effTol)
                return true;
        }
        return false;
    }
    case AnnotationTool::Line:
    case AnnotationTool::Arrow:
        return distanceToSegment(logicalPos, item.start, item.end) <= tol + 4.0;
    case AnnotationTool::Rectangle: {
        const QRectF r = normalizedRect(item.start, item.end);
        const QRectF outer = r.adjusted(-tol, -tol, tol, tol);
        const QRectF inner = r.adjusted(tol, tol, -tol, -tol);
        if (!outer.contains(logicalPos))
            return false;
        return inner.isEmpty() || !inner.contains(logicalPos);
    }
    case AnnotationTool::Circle: {
        const QRectF r = normalizedRect(item.start, item.end);
        if (r.width() < 2.0 || r.height() < 2.0)
            return r.adjusted(-tol, -tol, tol, tol).contains(logicalPos);
        const qreal rx = r.width() * 0.5;
        const qreal ry = r.height() * 0.5;
        const qreal cx = r.center().x();
        const qreal cy = r.center().y();
        const qreal dx = logicalPos.x() - cx;
        const qreal dy = logicalPos.y() - cy;
        const qreal normOut = (dx * dx) / ((rx + tol) * (rx + tol)) + (dy * dy) / ((ry + tol) * (ry + tol));
        if (normOut > 1.0)
            return false;
        const qreal irx = std::max<qreal>(1.0, rx - tol);
        const qreal iry = std::max<qreal>(1.0, ry - tol);
        if (rx <= tol || ry <= tol)
            return true;
        const qreal normIn = (dx * dx) / (irx * irx) + (dy * dy) / (iry * iry);
        return normIn >= 1.0;
    }
    case AnnotationTool::FilledRect:
    case AnnotationTool::Pixelate:
    case AnnotationTool::Blur:
    case AnnotationTool::Invert:
        return normalizedRect(item.start, item.end).adjusted(-4.0, -4.0, 4.0, 4.0).contains(logicalPos);
    case AnnotationTool::Counter: {
        const qreal r = std::clamp(12.0 + item.strokeWidth * 1.4, 13.0, 28.0);
        return std::hypot(logicalPos.x() - item.start.x(), logicalPos.y() - item.start.y()) <= r + 4.0;
    }
    case AnnotationTool::Text:
        return itemSelectionRect(item).adjusted(-6.0, -6.0, 6.0, 6.0).contains(logicalPos);
    }
    return false;
}

int AnnotationEngine::hitTestTopmost(const QPointF& logicalPos, qreal tolerance) const {
    for (int i = m_items.size() - 1; i >= 0; --i) {
        if (hitTestItem(m_items[i], logicalPos, tolerance))
            return i;
    }
    return -1;
}

void AnnotationEngine::translateItem(AnnotationItem& item, const QPointF& delta) {
    item.start += delta;
    item.end += delta;
    for (QPointF& pt : item.points)
        pt += delta;
}

void AnnotationEngine::resizeItemHandle(AnnotationItem& item, int handleIndex, const QPointF& newPos, bool shiftHeld) {
    if (item.tool == AnnotationTool::Line || item.tool == AnnotationTool::Arrow) {
        if (handleIndex == 0) {
            item.start = newPos;
            snapPoints(item.tool, item.end, item.start, shiftHeld);
        } else if (handleIndex == 1) {
            item.end = newPos;
            snapPoints(item.tool, item.start, item.end, shiftHeld);
        }
        return;
    }

    if (item.tool == AnnotationTool::Rectangle || item.tool == AnnotationTool::FilledRect
        || item.tool == AnnotationTool::Circle || item.tool == AnnotationTool::Pixelate
        || item.tool == AnnotationTool::Blur || item.tool == AnnotationTool::Invert) {
        const QRectF rNorm = normalizedRect(item.start, item.end);
        qreal l = rNorm.left();
        qreal t = rNorm.top();
        qreal r = rNorm.right();
        qreal b = rNorm.bottom();
        constexpr qreal minSize = 6.0;

        QPointF anchor;
        QPointF moving = newPos;
        switch (handleIndex) {
        case 0: // TopLeft -> anchor BottomRight
            anchor = QPointF(r, b);
            l = std::min(newPos.x(), r - minSize);
            t = std::min(newPos.y(), b - minSize);
            moving = QPointF(l, t);
            break;
        case 1: // TopRight -> anchor BottomLeft
            anchor = QPointF(l, b);
            r = std::max(newPos.x(), l + minSize);
            t = std::min(newPos.y(), b - minSize);
            moving = QPointF(r, t);
            break;
        case 2: // BottomRight -> anchor TopLeft
            anchor = QPointF(l, t);
            r = std::max(newPos.x(), l + minSize);
            b = std::max(newPos.y(), t + minSize);
            moving = QPointF(r, b);
            break;
        case 3: // BottomLeft -> anchor TopRight
            anchor = QPointF(r, t);
            l = std::min(newPos.x(), r - minSize);
            b = std::max(newPos.y(), t + minSize);
            moving = QPointF(l, b);
            break;
        default:
            return;
        }
        if (shiftHeld) {
            snapPoints(item.tool, anchor, moving, true);
            const QRectF sq = normalizedRect(anchor, moving);
            item.start = sq.topLeft();
            item.end = sq.bottomRight();
        } else {
            item.start = QPointF(l, t);
            item.end = QPointF(r, b);
        }
    }
}

void AnnotationEngine::renderItem(
    QPainter& painter,
    const AnnotationItem& item,
    const QImage& sourceSnapshot,
    const QSizeF& logicalCanvasSize,
    const QPointF& targetOriginInLogical,
    qreal scaleX,
    qreal scaleY) {
    auto mapPt = [&](const QPointF& logicalPt) -> QPointF {
        return QPointF(
            (logicalPt.x() - targetOriginInLogical.x()) * scaleX,
            (logicalPt.y() - targetOriginInLogical.y()) * scaleY);
    };

    const qreal avgScale = (scaleX + scaleY) * 0.5;
    const qreal penWidth = std::max<qreal>(1.0, item.strokeWidth * avgScale);

    painter.save();
    painter.setRenderHint(QPainter::Antialiasing, true);
    painter.setRenderHint(QPainter::SmoothPixmapTransform, true);

    switch (item.tool) {
    case AnnotationTool::Select:
        break;

    case AnnotationTool::Pencil:
    case AnnotationTool::Marker: {
        if (item.points.isEmpty())
            break;
        QColor c = item.color;
        qreal w = penWidth;
        if (item.tool == AnnotationTool::Marker) {
            c.setAlpha(96);
            w = std::max<qreal>(12.0 * avgScale, penWidth * 3.8);
        }
        QPen pen(c, w, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
        painter.setPen(pen);
        painter.setBrush(Qt::NoBrush);
        if (item.points.size() == 1) {
            const QPointF p0 = mapPt(item.points.first());
            painter.setBrush(c);
            painter.setPen(Qt::NoPen);
            painter.drawEllipse(p0, w * 0.5, w * 0.5);
        } else {
            QPainterPath path;
            path.moveTo(mapPt(item.points.first()));
            for (int i = 1; i + 1 < item.points.size(); ++i) {
                const QPointF p1 = mapPt(item.points[i]);
                const QPointF p2 = mapPt(item.points[i + 1]);
                path.quadTo(p1, (p1 + p2) * 0.5);
            }
            path.lineTo(mapPt(item.points.last()));
            painter.drawPath(path);
        }
        break;
    }

    case AnnotationTool::Line: {
        QPen pen(item.color, penWidth, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
        painter.setPen(pen);
        painter.drawLine(mapPt(item.start), mapPt(item.end));
        break;
    }

    case AnnotationTool::Arrow: {
        const QPointF p1 = mapPt(item.start);
        const QPointF p2 = mapPt(item.end);
        const qreal dx = p2.x() - p1.x();
        const qreal dy = p2.y() - p1.y();
        const qreal len = std::hypot(dx, dy);
        if (len < 1.0)
            break;

        const qreal headLen = std::clamp(penWidth * 4.2, 12.0 * avgScale, std::max(12.0 * avgScale, len * 0.55));
        const qreal headWidth = headLen * 0.62;
        const qreal ux = dx / len;
        const qreal uy = dy / len;
        const QPointF base = p2 - QPointF(ux * headLen * 0.78, uy * headLen * 0.78);

        QPen pen(item.color, penWidth, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
        painter.setPen(pen);
        painter.drawLine(p1, base);

        const QPointF ortho(-uy, ux);
        const QPointF tip = p2;
        const QPointF left = p2 - QPointF(ux * headLen, uy * headLen) + ortho * (headWidth * 0.5);
        const QPointF right = p2 - QPointF(ux * headLen, uy * headLen) - ortho * (headWidth * 0.5);

        QPolygonF head;
        head << tip << left << base << right;
        painter.setPen(Qt::NoPen);
        painter.setBrush(item.color);
        painter.drawPolygon(head);
        break;
    }

    case AnnotationTool::Rectangle: {
        const QRectF r = normalizedRect(mapPt(item.start), mapPt(item.end));
        QPen pen(item.color, penWidth, Qt::SolidLine, Qt::SquareCap, Qt::MiterJoin);
        painter.setPen(pen);
        painter.setBrush(Qt::NoBrush);
        painter.drawRect(r);
        break;
    }

    case AnnotationTool::FilledRect: {
        const QRectF r = normalizedRect(mapPt(item.start), mapPt(item.end));
        painter.setPen(Qt::NoPen);
        painter.setBrush(item.color);
        painter.drawRoundedRect(r, 4.0 * avgScale, 4.0 * avgScale);
        break;
    }

    case AnnotationTool::Circle: {
        const QRectF r = normalizedRect(mapPt(item.start), mapPt(item.end));
        QPen pen(item.color, penWidth, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
        painter.setPen(pen);
        painter.setBrush(Qt::NoBrush);
        painter.drawEllipse(r);
        break;
    }

    case AnnotationTool::Text: {
        if (item.text.isEmpty())
            break;
        const QPointF pos = mapPt(item.start);
        QFont font(QStringLiteral("Noto Sans"));
        font.setPixelSize(std::max(10, static_cast<int>(std::round(item.fontSize * avgScale))));
        font.setWeight(QFont::DemiBold);
        painter.setFont(font);
        const bool isDarkColor = (0.299 * item.color.redF() + 0.587 * item.color.greenF() + 0.114 * item.color.blueF()) < 0.45;
        const QColor shadowColor = isDarkColor ? QColor(255, 255, 255, 190) : QColor(0, 0, 0, 175);
        const QStringList lines = item.text.split(QLatin1Char('\n'));
        const QFontMetricsF fm(font);
        const qreal lineH = fm.lineSpacing();
        for (int i = 0; i < lines.size(); ++i) {
            const QPointF linePt(pos.x(), pos.y() + fm.ascent() + i * lineH);
            painter.setPen(shadowColor);
            painter.drawText(linePt + QPointF(1.0 * avgScale, 1.0 * avgScale), lines[i]);
            painter.setPen(item.color);
            painter.drawText(linePt, lines[i]);
        }
        break;
    }

    case AnnotationTool::Counter: {
        const QPointF center = mapPt(item.start);
        const qreal radius = std::clamp(12.0 + item.strokeWidth * 1.4, 13.0, 28.0) * avgScale;
        const bool isDarkColor = (0.299 * item.color.redF() + 0.587 * item.color.greenF() + 0.114 * item.color.blueF()) < 0.52;
        const QColor fg = isDarkColor ? Qt::white : QColor(QStringLiteral("#1a1115"));
        const QColor ring = isDarkColor ? QColor(255, 255, 255, 220) : QColor(20, 16, 18, 210);

        painter.setPen(QPen(ring, std::max<qreal>(2.0, 2.0 * avgScale)));
        painter.setBrush(item.color);
        painter.drawEllipse(center, radius, radius);

        QFont font(QStringLiteral("Noto Sans"));
        font.setPixelSize(std::max(11, static_cast<int>(std::round(radius * 1.05))));
        font.setWeight(QFont::Bold);
        painter.setFont(font);
        painter.setPen(fg);
        const QRectF textRect(center.x() - radius, center.y() - radius, radius * 2.0, radius * 2.0);
        painter.drawText(textRect, Qt::AlignCenter, QString::number(item.counterNumber));
        break;
    }

    case AnnotationTool::Pixelate:
    case AnnotationTool::Blur:
    case AnnotationTool::Invert: {
        if (sourceSnapshot.isNull() || logicalCanvasSize.width() <= 0.0 || logicalCanvasSize.height() <= 0.0)
            break;
        const QRectF logicalRect = normalizedRect(item.start, item.end);
        const qreal snapScaleX = sourceSnapshot.width() / logicalCanvasSize.width();
        const qreal snapScaleY = sourceSnapshot.height() / logicalCanvasSize.height();
        const QRect srcRect = QRect(
            static_cast<int>(std::floor(logicalRect.left() * snapScaleX)),
            static_cast<int>(std::floor(logicalRect.top() * snapScaleY)),
            std::max(1, static_cast<int>(std::ceil(logicalRect.width() * snapScaleX))),
            std::max(1, static_cast<int>(std::ceil(logicalRect.height() * snapScaleY))))
            .intersected(sourceSnapshot.rect());
        if (srcRect.isEmpty())
            break;

        const QImage patch = sourceSnapshot.copy(srcRect);
        QImage filtered;
        if (item.tool == AnnotationTool::Pixelate)
            filtered = pixelateRegion(patch, static_cast<int>(std::max<qreal>(8.0, item.strokeWidth * 3.0 * snapScaleX)));
        else if (item.tool == AnnotationTool::Blur)
            filtered = fastBoxBlur(patch, static_cast<int>(std::max<qreal>(5.0, item.strokeWidth * 2.2 * snapScaleX)));
        else
            filtered = invertRegion(patch);

        const QRectF dstRect = normalizedRect(mapPt(item.start), mapPt(item.end));
        painter.drawImage(dstRect, filtered, QRectF(filtered.rect()));
        break;
    }
    }

    painter.restore();
}

void AnnotationEngine::renderAll(
    QPainter& painter,
    const QImage& sourceSnapshot,
    const QSizeF& logicalCanvasSize,
    const QPointF& targetOriginInLogical,
    qreal scaleX,
    qreal scaleY) const {
    for (const AnnotationItem& item : m_items) {
        renderItem(painter, item, sourceSnapshot, logicalCanvasSize, targetOriginInLogical, scaleX, scaleY);
    }
}

QImage AnnotationEngine::renderFinalCropped(
    const QImage& snapshot,
    const QRectF& logicalSelection,
    const QSizeF& logicalCanvasSize) const {
    if (snapshot.isNull() || logicalSelection.isEmpty() || logicalCanvasSize.width() <= 0.0 || logicalCanvasSize.height() <= 0.0)
        return {};

    const qreal scaleX = snapshot.width() / logicalCanvasSize.width();
    const qreal scaleY = snapshot.height() / logicalCanvasSize.height();

    const QRect cropRect = QRect(
        static_cast<int>(std::round(logicalSelection.left() * scaleX)),
        static_cast<int>(std::round(logicalSelection.top() * scaleY)),
        std::max(1, static_cast<int>(std::round(logicalSelection.width() * scaleX))),
        std::max(1, static_cast<int>(std::round(logicalSelection.height() * scaleY))))
        .intersected(snapshot.rect());

    if (cropRect.isEmpty())
        return {};

    QImage out = snapshot.copy(cropRect).convertToFormat(QImage::Format_ARGB32_Premultiplied);
    QPainter p(&out);
    renderAll(p, snapshot, logicalCanvasSize, logicalSelection.topLeft(), scaleX, scaleY);
    p.end();
    return out;
}

} // namespace veyra::capture
