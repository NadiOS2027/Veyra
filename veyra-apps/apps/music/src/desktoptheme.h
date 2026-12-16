#pragma once

#include <QObject>
#include <QVariantMap>

#include "veyra_app_bridge.hpp"
#include "i18n.h"

class DesktopTheme : public QObject {
  Q_OBJECT
  Q_PROPERTY(QVariantMap colors READ colors NOTIFY changed)
  Q_PROPERTY(bool available READ available NOTIFY changed)
  Q_PROPERTY(bool dark READ dark NOTIFY changed)
  Q_PROPERTY(QString fontFamily READ fontFamily NOTIFY changed)
  Q_PROPERTY(QString language READ language NOTIFY changed)
  Q_PROPERTY(bool isChinese READ isChinese NOTIFY changed)
  Q_PROPERTY(QString appTitle READ appTitle NOTIFY changed)

public:
  explicit DesktopTheme(QObject *parent = nullptr);

  QVariantMap colors() const { return m_colors; }
  bool available() const { return !m_colors.isEmpty(); }
  bool dark() const { return m_bridge.darkMode(); }
  QString fontFamily() const { return m_bridge.fontFamily(); }
  QString language() const { return m_bridge.language(); }
  bool isChinese() const { return m_bridge.isChinese(); }
  QString appTitle() const { return m_bridge.appTitle(QStringLiteral("Music"), QStringLiteral("音乐")); }

  Q_INVOKABLE QString trBi(const QString &en, const QString &zh) const {
    return m_bridge.trBi(en, zh);
  }
  Q_INVOKABLE QString translate(const QString &en) const {
    return i18n::translateFor(en, isChinese());
  }
  Q_INVOKABLE QString translateArgs(const QString &en, const QVariantList &args) const {
    return i18n::format(en, args, isChinese());
  }
  Q_INVOKABLE QString searchKeywords(const QString &enTerms) const {
    return i18n::searchKeywords(enTerms);
  }

signals:
  void changed();

private:
  void rebuild();

  veyra::apps::VeyraAppBridge m_bridge;
  QVariantMap m_colors;
};
