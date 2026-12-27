#include "theme_provider.h"

#include <QColor>
#include <QPainter>
#include <QPen>

ThemeImageProvider::ThemeImageProvider()
    : QQuickImageProvider(QQmlImageProviderBase::Pixmap)
{
}

QPixmap ThemeImageProvider::requestPixmap(const QString &id, QSize *size, const QSize &requestedSize)
{
    QPixmap pixmap(64, 64);
    pixmap.fill(QColor(QStringLiteral("#0e7c86")));

    QPainter painter(&pixmap);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(QPen(Qt::white, 5));

    if (id.contains(QStringLiteral("search"))) {
        painter.drawEllipse(14, 14, 28, 28);
        painter.drawLine(36, 36, 50, 50);
    } else {
        painter.drawRect(14, 14, 36, 36);
    }

    if (size) {
        *size = pixmap.size();
    }
    if (requestedSize.isValid()) {
        return pixmap.scaled(requestedSize, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    }
    return pixmap;
}

void register_theme_provider(QQmlApplicationEngine *engine)
{
    engine->addImageProvider(QStringLiteral("theme"), new ThemeImageProvider());
}
