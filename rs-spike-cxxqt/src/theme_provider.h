#pragma once

#include <QPixmap>
#include <QQmlApplicationEngine>
#include <QQuickImageProvider>
#include <QString>

// Spike image provider for the "theme" scheme (image://theme/...).
// Elements under test: draw recognisable glyphs procedurally instead of
// loading real icon files, so a rendered icon proves the provider path.
class ThemeImageProvider final : public QQuickImageProvider
{
public:
    ThemeImageProvider();
    QPixmap requestPixmap(const QString &id, QSize *size, const QSize &requestedSize) override;
};

// Creates the provider and registers it on the engine under "theme".
// The engine takes ownership of the provider.
void register_theme_provider(QQmlApplicationEngine *engine);
