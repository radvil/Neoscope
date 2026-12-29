#include "theme_provider.h"

#include <QCoreApplication>
#include <QFile>
#include <QIcon>
#include <QMetaObject>
#include <QPixmap>
#include <QThread>
#include <QUrl>

ThemeImageProvider::ThemeImageProvider()
    : QQuickImageProvider(QQuickImageProvider::Image)
{
}

QImage ThemeImageProvider::requestImage(const QString &id, QSize *size, const QSize &requestedSize)
{
    // QML percent-encodes the icon name (encodeURIComponent).
    const QString iconName = QUrl::fromPercentEncoding(id.section(QLatin1Char('?'), 0, 0).toUtf8());
    const int w = (requestedSize.width() > 0) ? requestedSize.width() : 48;
    const int h = (requestedSize.height() > 0) ? requestedSize.height() : 48;

    auto render = [&]() -> QImage {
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

        QImage image = icon.isNull() ? QImage(w, h, QImage::Format_ARGB32_Premultiplied)
                                     : icon.pixmap(w, h).toImage();
        if (image.isNull()) {
            image = QImage(w, h, QImage::Format_ARGB32_Premultiplied);
            image.fill(Qt::transparent);
        }
        if (requestedSize.isValid() && image.size() != requestedSize) {
            return image.scaled(requestedSize, Qt::KeepAspectRatio, Qt::SmoothTransformation);
        }
        return image;
    };

    QImage image;
    // QIcon/theme engines may create QObjects parented to the application and
    // are not safe to use from Qt Quick's image loading thread. Resolve icons on
    // the GUI thread, then return the resulting image to the caller.
    if (QCoreApplication::instance() != nullptr
        && QThread::currentThread() != QCoreApplication::instance()->thread()) {
        QMetaObject::invokeMethod(
            QCoreApplication::instance(),
            [&]() { image = render(); },
            Qt::BlockingQueuedConnection);
    } else {
        image = render();
    }

    if (size) {
        *size = image.size();
    }
    return image;
}

extern "C" void register_theme_provider(QQmlApplicationEngine *engine)
{
    if (engine == nullptr) {
        return;
    }
    engine->addImageProvider(QStringLiteral("theme"), new ThemeImageProvider());
}
