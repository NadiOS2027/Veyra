#include "roundedart.h"
#include "m3shape.h"
#include "m3motion.h"
#include "scrimcontrast.h"
#include "softimage.h"
#include <QFileInfo>
#include <QCache>
#include <QSet>
#include <QCoreApplication>
#include <QImageReader>
#include <QPainter>
#include <QPainterPath>
#include <QThread>
#include <QQuickWindow>
#include <QThreadPool>
#include <QtMath>
#include <QtConcurrentRun>
#include <utility>

static QCache<QString, QImage> cache(8 * 1024 * 1024);
// Accessed only on the GUI thread. Views requesting the same local cover
// subscribe to one decode; QImage then shares its pixels without copying.
// https://doc.qt.io/qt-6/threads-modules.html#threads-and-implicitly-shared-classes
static QHash<QString, QFutureWatcher<QImage> *> localLoads;
// Covers are decoded here rather than on Qt's global pool, so a burst of rows
// scrolling in cannot take every thread the rest of the app shares. Two
// threads keep a fast disk busy while leaving the GUI thread a core.
static QThreadPool *decodePool() {
  static QThreadPool *pool = nullptr;
  if (!pool) {
    pool = new QThreadPool(QCoreApplication::instance());
    pool->setMaxThreadCount(qBound(2, QThread::idealThreadCount() / 2, 4));
  }
  return pool;
}
RoundedArt::RoundedArt(QQuickItem *p) : QQuickPaintedItem(p) {
  setAntialiasing(true);
}
RoundedArt::~RoundedArt() = default;
void RoundedArt::setAnimation(MotionArtwork *animation) {
  if(m_animation==animation)return;
  if(m_animation)disconnect(m_animation,nullptr,this,nullptr);
  m_animation=animation;
  if(animation)connect(animation,&MotionArtwork::frameChanged,this,[this]{fitTextureSize();emit readyChanged();update();});
  emit animationChanged();emit readyChanged();update();
}
void RoundedArt::soften() {
  m_softImage = softimage::softened(m_image, m_blur);
  if (m_blur > 0) m_scrimSamples = scrimcontrast::sample(shown());
  else m_scrimSamples.clear();
  // A source change already carries the softened old cover. Blur it again
  // only when the blur radius itself changes.
  if (!m_previous.isNull() && m_softPrevious.isNull())
    m_softPrevious = softimage::softened(m_previous, m_blur);
  if (m_blur > 0 && !m_previous.isNull() && m_scrimPreviousSamples.isEmpty())
    m_scrimPreviousSamples = scrimcontrast::sample(m_softPrevious.isNull() ? m_previous : m_softPrevious);
}
const QImage &RoundedArt::shown() const {
  return m_blur > 0 && !m_softImage.isNull() ? m_softImage : m_image;
}
void RoundedArt::setBlur(int radius) {
  radius = qBound(0, radius, 128);
  if (radius == m_blur)
    return;
  m_blur = radius;
  m_softPrevious = {};
  m_scrimPreviousSamples.clear();
  soften();
  fitTextureSize();
  emit blurChanged();
  update();
}
void RoundedArt::finishTransition(){
  if(m_fade)m_fade->stop();
  m_previous={};m_softPrevious={};m_scrimPreviousSamples.clear();m_mix=1;fitTextureSize();emit transitionChanged();emit readyChanged();update();
}
void RoundedArt::setCrossfade(bool value){if(value==m_crossfade)return;m_crossfade=value;if(!value)finishTransition();emit crossfadeChanged();}
void RoundedArt::imageReady(){
  soften();
  fitTextureSize();
  if(m_crossfade && !m_previous.isNull() && !m_image.isNull()){
    if(!m_fade){
      m_fade=std::make_unique<QVariantAnimation>();
      // ExpressiveMotionTokens.kt:24-25 gives DefaultEffects 1/1600.
      // Theme.springEffects uses the same solved spring for the palette, so
      // artwork and colour settle together without crossing a wrong value.
      const auto token=m3::springTokens(true, QStringLiteral("defaultEffects"));
      const auto spring=m3::spring(token.damping,token.stiffness);
      QEasingCurve curve(QEasingCurve::BezierSpline);
      for(int i=0;i+5<spring.curve.size();i+=6)
        curve.addCubicBezierSegment(
          QPointF(spring.curve[i].toDouble(),spring.curve[i+1].toDouble()),
          QPointF(spring.curve[i+2].toDouble(),spring.curve[i+3].toDouble()),
          QPointF(spring.curve[i+4].toDouble(),spring.curve[i+5].toDouble()));
      m_fade->setDuration(spring.durationMs);
      m_fade->setStartValue(0.0);m_fade->setEndValue(1.0);
      m_fade->setEasingCurve(curve);
      connect(m_fade.get(),&QVariantAnimation::valueChanged,this,[this](const QVariant &value){m_mix=value.toReal();update();});
      connect(m_fade.get(),&QVariantAnimation::finished,this,&RoundedArt::finishTransition);
    }
    m_fade->stop();m_mix=0;m_fade->start();emit transitionChanged();
  }else finishTransition();
  emit readyChanged();update();
}
void RoundedArt::setSource(const QUrl &v) {
  if (m_source == v)
    return;
  if(m_fade)m_fade->stop();
  if(m_crossfade && !v.isEmpty()){
    if(!m_image.isNull()){m_previous=m_image;m_softPrevious=m_softImage;m_scrimPreviousSamples=m_scrimSamples;m_previousFit=m_fit;}
    m_mix=0;
  }else {m_previous={};m_softPrevious={};m_scrimPreviousSamples.clear();m_mix=1;}
  m_source = v;m_originalSizeFallback=false;emit transitionChanged();
  emit sourceChanged();
  reload();
}
void RoundedArt::reload(bool preserve) {
  // Whatever a running decode was reading is no longer what this surface
  // shows, so its result is discarded when it arrives.
  ++m_decode;
  if(!preserve){m_image = {};m_softImage = {};m_scrimSamples.clear();fitTextureSize();}
  emit readyChanged();
  update();
  if (m_source.isEmpty() || !m_source.isLocalFile()) {
    finishTransition();
    return;
  }
  const auto key = m_source.toString() + QLatin1Char('|') + QString::number(m_pixels);
  if (auto img = cache.object(key)) {
    m_image = *img;
    imageReady();
    return;
  }
  const QString path=m_source.toLocalFile();
  const int pixels=m_pixels;
  const quint64 token=++m_decode;
  auto *watcher=localLoads.value(key);
  const bool start = !watcher;
  if (start) {
    watcher=new QFutureWatcher<QImage>(QCoreApplication::instance());
    localLoads.insert(key,watcher);
    connect(watcher,&QFutureWatcherBase::finished,watcher,[watcher,key]{
      if(localLoads.value(key)==watcher) {
        localLoads.remove(key);
        const auto image=watcher->result();
        if(!image.isNull())cache.insert(key,new QImage(image),image.sizeInBytes());
      }
      watcher->deleteLater();
    });
  }
  connect(watcher,&QFutureWatcherBase::finished,this,[this,watcher,token]{
    if(token!=m_decode)return;
    m_image=watcher->result();
    imageReady();
  });
  if(start)watcher->setFuture(QtConcurrent::run(decodePool(),[path,pixels]{
    const QFileInfo file(path);
    if(file.size()>2*1024*1024)return QImage();
    QImageReader reader(file.absoluteFilePath());reader.setAutoTransform(true);
    const auto size=reader.size();
    if(!size.isValid()||size.width()>4096||size.height()>4096)return QImage();
    reader.setScaledSize(size.scaled(pixels,pixels,Qt::KeepAspectRatio));
    QImage image=reader.read();
    if(image.format()==QImage::Format_RGB32)image=std::move(image).convertToFormat(QImage::Format_RGB888);
    return image;
  }));
}
// A painted surface keeps a render target the size of the item, and the scene
// graph a texture beside it. Neither needs more pixels than the picture drawn
// into them: a cover decoded at `pixels`, or softened down to a wash, carries
// no detail above its own resolution, and rasterising it into a buffer several
// times that size costs the difference twice over for nothing. The ambient
// backdrop is the case that pays: a 160px cover filling a window was taking a
// multi-megabyte target at both ends.
//
// The cap only applies where the item has no rounded or shaped edge. That edge
// is masked into the same target, and it is the one thing in the surface that
// does need the item's own resolution to stay crisp.
void RoundedArt::fitTextureSize() {
  const qreal dpr = window() ? window()->effectiveDevicePixelRatio() : 1.0;
  const QSize full(qCeil(width() * dpr), qCeil(height() * dpr));
  // Nothing drawn needs no target at all. A surface waiting on its cover, or
  // one whose cover never arrives, was still being given a buffer the size of
  // the item at both ends; a single pixel stretched over it is the same
  // transparency, and the real target is put back the moment a picture lands.
  const QImage &art = m_animation && !m_animation->frame().isNull() ? m_animation->frame() : shown();
  const QImage &behind = m_blur > 0 && !m_softPrevious.isNull() ? m_softPrevious : m_previous;
  if (art.isNull() && behind.isNull()) {
    setTextureSize(QSize(1, 1));
    return;
  }
  if (full.isEmpty() || m_radius > 0 || m3::hasShape(m_shape)) {
    setTextureSize({});
    return;
  }
  // Qt's empty textureSize means item-sized. During decode the prior image
  // is still painted, so keep its small target instead of a window-sized one.
  // QQuickPaintedItem::textureSize, Qt 6 documentation.
  const QImage &sized = art.isNull() ? behind : art;
  const int carried = qMax(sized.width(), sized.height());
  const int spans = qMax(full.width(), full.height());
  if (carried >= spans) {
    setTextureSize({});
    return;
  }
  setTextureSize(QSize(qMax(1, full.width() * carried / spans),
                       qMax(1, full.height() * carried / spans)));
}
qreal RoundedArt::minimumContrast(const QColor &surface, const QColor &ink, qreal alpha) const {
  if (m_scrimSamples.isEmpty() && !shown().isNull())
    m_scrimSamples = scrimcontrast::sample(shown());
  const QImage &previous = m_blur > 0 && !m_softPrevious.isNull() ? m_softPrevious : m_previous;
  if (m_scrimPreviousSamples.isEmpty() && !previous.isNull())
    m_scrimPreviousSamples = scrimcontrast::sample(previous);
  return scrimcontrast::minimumContrast({&m_scrimSamples, &m_scrimPreviousSamples}, surface, ink, alpha);
}

qreal RoundedArt::minimumScrim(const QColor &surface, const QColor &ink,
                               qreal base, qreal target) const {
  // Palette motion can call this each frame; each solve reads at most two
  // fixed 16 by 16 grids sampled when the covers were decoded.
  minimumContrast(surface, ink, base);
  return scrimcontrast::minimumScrim({&m_scrimSamples, &m_scrimPreviousSamples}, surface, ink, base, target);
}
void RoundedArt::geometryChange(const QRectF &current, const QRectF &previous) {
  QQuickPaintedItem::geometryChange(current, previous);
  fitTextureSize();
}
void RoundedArt::paint(QPainter *p) {
  const auto &image=m_animation && !m_animation->frame().isNull()?m_animation->frame():shown();
  const auto &previous=m_blur>0 && !m_softPrevious.isNull()?m_softPrevious:m_previous;
  if(image.isNull() && previous.isNull())return;
  p->save();QPainterPath path;
  if(m3::hasShape(m_shape))path=m3::shapePath(m_shape,boundingRect(),m_toShape,m_morph);
  else path.addRoundedRect(boundingRect(),m_radius,m_radius);
  p->setClipPath(path);p->setRenderHint(QPainter::SmoothPixmapTransform);
  const auto draw=[&](const QImage &art,bool fit,qreal opacity){if(art.isNull())return;const auto s=QSizeF(art.size()).scaled(boundingRect().size(),fit?Qt::KeepAspectRatio:Qt::KeepAspectRatioByExpanding);p->setOpacity(opacity);p->drawImage(QRectF((width()-s.width())/2,(height()-s.height())/2,s.width(),s.height()),art);};
  if(!previous.isNull()){
    draw(previous,m_previousFit,1);
    // Source with fractional coverage interpolates premultiplied color and alpha.
    // Plus with painter opacity does not preserve alpha in Qt's raster backend.
    p->setCompositionMode(QPainter::CompositionMode_Source);
    if(!image.isNull() && m_fit){
      const auto s=QSizeF(image.size()).scaled(boundingRect().size(),Qt::KeepAspectRatio);
      QPainterPath outside,inside;outside.addRect(boundingRect());inside.addRect(QRectF((width()-s.width())/2,(height()-s.height())/2,s.width(),s.height()));
      p->setCompositionMode(QPainter::CompositionMode_DestinationOut);p->setOpacity(m_mix);p->fillPath(outside.subtracted(inside),Qt::black);p->setCompositionMode(QPainter::CompositionMode_Source);
    }
    draw(image,m_fit,m_mix);
  }else draw(image,m_fit,1);
  p->restore();
}

void RoundedArt::clearCaches() {
  cache.clear();localLoads.clear();
}
// The source is the same; what it stands for is not. Drop the decoded copy
// so the reload cannot answer from memory, and keep the old picture up, as a
// crossfade origin where there is one, until the new one arrives.
void RoundedArt::refresh() {
  const auto key=m_source.toString()+QLatin1Char('|')+QString::number(m_pixels);
  cache.remove(key);
  localLoads.remove(key);
  if(m_fade)m_fade->stop();
  if(m_crossfade && !m_image.isNull()){m_previous=m_image;m_softPrevious=m_softImage;m_scrimPreviousSamples=m_scrimSamples;m_previousFit=m_fit;m_mix=0;}
  emit transitionChanged();
  reload(true);
}

QColor RoundedArt::seedColor() const {
  if(m_image.isNull())return QColor(Qt::transparent);
  const auto sample=m_image.scaled(24,24,Qt::IgnoreAspectRatio,Qt::FastTransformation);
  double weights[24]={},red[24]={},green[24]={},blue[24]={};
  for(int y=0;y<sample.height();++y)for(int x=0;x<sample.width();++x){const auto c=sample.pixelColor(x,y);
    if(c.alphaF()<0.5 || c.hslSaturationF()<0.12 || c.lightnessF()<0.08 || c.lightnessF()>0.92)continue;
    const int bin=qBound(0,int(c.hslHueF()*24),23);const auto w=c.hslSaturationF();weights[bin]+=w;red[bin]+=c.redF()*w;green[bin]+=c.greenF()*w;blue[bin]+=c.blueF()*w;
  }
  int best=0;for(int i=1;i<24;++i)if(weights[i]>weights[best])best=i;
  if(weights[best]==0)return QColor(Qt::transparent);
  return QColor::fromRgbF(red[best]/weights[best],green[best]/weights[best],blue[best]/weights[best]);
}
