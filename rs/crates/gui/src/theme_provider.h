#pragma once

#include <QQuickImageProvider>
#include <QPixmap>
#include <QString>
#include <QSize>
#include <QQmlApplicationEngine>

class ThemeImageProvider final : public QQuickImageProvider
{
public:
    ThemeImageProvider();

    QPixmap requestPixmap(const QString &id, QSize *size, const QSize &requestedSize) override;
};

extern "C" void register_theme_provider(QQmlApplicationEngine *engine);
