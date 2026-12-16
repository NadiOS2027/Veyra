#pragma once

#include <QString>
#include <QVariantList>

namespace i18n {

void setChinese(bool zh);
bool isChinese();

QString translateFor(const QString &en, bool zh);
QString tr(const QString &en);
QString format(const QString &en, const QVariantList &args, bool zh);
QString format(const QString &en, const QVariantList &args);
QString searchKeywords(const QString &enTerms);

} // namespace i18n
