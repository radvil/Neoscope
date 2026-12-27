#include "gui_backend.h"

#include <QColor>
#include <QDebug>
#include <QQmlContext>
#include <QTimer>

GuiBackend::GuiBackend(QObject *parent)
    : QObject(parent)
    , m_searchPosition(QStringLiteral("center"))
    , m_maxVisibleRows(6)
{
    // P6-T01 stub: show window on startup for manual verification.
    QTimer::singleShot(0, this, [this]() {
        Q_EMIT visibilityChanged(true);
    });
}

QString GuiBackend::searchPosition() const
{
    return m_searchPosition;
}

int GuiBackend::maxVisibleRows() const
{
    return m_maxVisibleRows;
}

QVariantMap GuiBackend::currentPalette() const
{
    // Default palette keys match src/backend/paths.py DEFAULT_PALETTE.
    // border is returned as a QColor because Theme.qml reads pal.border.r/g/b.
    QVariantMap p;
    p.insert(QStringLiteral("name"), QStringLiteral("default"));
    p.insert(QStringLiteral("bg"), QStringLiteral("#1e1e2e"));
    p.insert(QStringLiteral("surface"), QStringLiteral("#2a2b3d"));
    p.insert(QStringLiteral("fg"), QStringLiteral("#cdd6f4"));
    p.insert(QStringLiteral("muted"), QStringLiteral("#7f849c"));
    p.insert(QStringLiteral("accent"), QStringLiteral("#89b4fa"));
    p.insert(QStringLiteral("border"), QColor(QStringLiteral("#45475a")));
    return p;
}

QVariantMap GuiBackend::uiSlotForResult(const QVariantMap &result, const QString &slot) const
{
    Q_UNUSED(result);
    Q_UNUSED(slot);
    return {};
}

QVariantList GuiBackend::search(const QString &text) const
{
    Q_UNUSED(text);
    return {};
}

QString GuiBackend::keybindingAction(const QVariantMap &result, const QString &combo) const
{
    Q_UNUSED(result);
    Q_UNUSED(combo);
    return QString();
}

bool GuiBackend::activateAction(const QVariantMap &result, const QString &action) const
{
    Q_UNUSED(result);
    Q_UNUSED(action);
    return false;
}

void GuiBackend::notifyHidden()
{
    qInfo() << "neoscope-gui: notifyHidden (stub)";
}

void GuiBackend::launchResult(const QVariantMap &result, bool secondary) const
{
    Q_UNUSED(secondary);
    qInfo() << "neoscope-gui: launchResult (stub)" << result.value(QStringLiteral("title")).toString();
}

void GuiBackend::cycleColorscheme(int delta)
{
    Q_UNUSED(delta);
    qInfo() << "neoscope-gui: cycleColorscheme (stub)";
    Q_EMIT const_cast<GuiBackend *>(this)->paletteChanged();
}


extern "C" GuiBackend *create_gui_backend()
{
    return new GuiBackend();
}

extern "C" void install_backend(QQmlApplicationEngine *engine, GuiBackend *backend)
{
    if (engine == nullptr || backend == nullptr) {
        return;
    }
    engine->rootContext()->setContextProperty(QStringLiteral("backend"), backend);
}
