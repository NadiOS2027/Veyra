#include "desktoptheme.h"

#include "m3color.h"

#include <QColor>

DesktopTheme::DesktopTheme(QObject *parent)
    : QObject(parent), m_bridge(QDBusConnection::sessionBus(), this) {
  connect(&m_bridge, &veyra::apps::VeyraAppBridge::stateChanged, this, &DesktopTheme::rebuild);
  rebuild();
}

void DesktopTheme::rebuild() {
  i18n::setChinese(m_bridge.isChinese());
  const bool isDark = m_bridge.darkMode();
  const QColor accent = m_bridge.accentColor().isValid() ? m_bridge.accentColor()
                                                          : QColor(QStringLiteral("#3B82F6"));

  // Start with full Material 3 derived scheme so every auxiliary role (surfaceDim,
  // inverseSurface, error, *Fixed) is populated, then overlay Veyra's exact Monet tokens.
  QVariantMap resolved = m3::scheme(accent, isDark);
  const QVariantMap bridgePalette = m_bridge.palette();
  for (auto it = bridgePalette.constBegin(); it != bridgePalette.constEnd(); ++it) {
    const QColor c(it.value().toString());
    if (c.isValid()) {
      resolved.insert(it.key(), c);
    }
  }

  if (resolved.contains(QStringLiteral("surface"))) {
    resolved.insert(QStringLiteral("background"), resolved.value(QStringLiteral("surface")));
  }
  if (resolved.contains(QStringLiteral("onSurface"))) {
    resolved.insert(QStringLiteral("onBackground"), resolved.value(QStringLiteral("onSurface")));
  }
  if (resolved.contains(QStringLiteral("primary"))) {
    resolved.insert(QStringLiteral("surfaceTint"), resolved.value(QStringLiteral("primary")));
  }
  if (resolved.contains(QStringLiteral("surfaceContainerHighest"))) {
    resolved.insert(QStringLiteral("surfaceVariant"),
                    resolved.value(QStringLiteral("surfaceContainerHighest")));
  }

  m_colors = resolved;
  emit changed();
}
