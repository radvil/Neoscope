#include "theme_provider.h"

#include <QFile>
#include <QIcon>
#include <QUrl>

ThemeImageProvider::ThemeImageProvider()
    : QQuickImageProvider(QQuickImageProvider::Pixmap)
{
}

QPixmap ThemeImageProvider::requestPixmap(const QString &id, QSize *size, const QSize &requestedSize)
{
    // QML percent-encodes the icon name (encodeURIComponent).
    const QString iconName = QUrl::fromPercentEncoding(id.section(QLatin1Char('?'), 0, 0).toUtf8());
    const int w = (requestedSize.width() > 0) ? requestedSize.width() : 48;
    const int h = (requestedSize.height() > 0) ? requestedSize.height() : 48;

    QIcon icon;
    if (!iconName.isEmpty()) {
        if (QFile::exists(iconName)) {
            icon = QIcon(iconName);
        } else {
            icon = QIcon::fromTheme(iconName);
        }
    }
    if (icon.isNull()) {
        for (const char *fallback : {"application-x-executable", "image-missing"}) {
            icon = QIcon::fromTheme(QString::fromLatin1(fallback));
            if (!icon.isNull()) {
                break;
            }
        }
    }

    QPixmap pixmap = icon.isNull() ? QPixmap(w, h) : icon.pixmap(w, h);
    if (pixmap.isNull()) {
        pixmap = QPixmap(w, h);
        pixmap.fill(Qt::transparent);
    }
    if (size) {
        *size = pixmap.size();
    }
    if (requestedSize.isValid() && pixmap.size() != requestedSize) {
        return pixmap.scaled(requestedSize, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    }
    return pixmap;
}

extern "C" void register_theme_provider(QQmlApplicationEngine *engine)
{
    if (engine == nullptr) {
        return;
    }
    engine->addImageProvider(QStringLiteral("theme"), new ThemeImageProvider());
}
