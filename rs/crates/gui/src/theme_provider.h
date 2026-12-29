#pragma once

#include <QImage>
#include <QQmlApplicationEngine>
#include <QQuickImageProvider>
#include <QSize>
#include <QString>

class ThemeImageProvider final : public QQuickImageProvider
{
public:
    ThemeImageProvider();

    QImage requestImage(const QString &id, QSize *size, const QSize &requestedSize) override;
};

extern "C" void register_theme_provider(QQmlApplicationEngine *engine);
