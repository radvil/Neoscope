#include "gui_backend.h"

#include <QColor>
#include <QDebug>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlContext>
#include <QTimer>

extern "C" {
char *neoscope_gui_search(const char *query);
bool neoscope_gui_launch(const char *exec, bool terminal);
void neoscope_gui_free_string(char *s);
}

GuiBackend::GuiBackend(QObject *parent)
    : QObject(parent)
    , m_searchPosition(QStringLiteral("center"))
    , m_maxVisibleRows(6)
{
    // P6-T02: show on startup for manual check (daemon-driven visibility comes later).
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
    const QByteArray q = text.toUtf8();
    char *json = neoscope_gui_search(q.constData());
    if (json == nullptr) {
        return {};
    }
    const QByteArray bytes(json);
    neoscope_gui_free_string(json);

    const QJsonDocument doc = QJsonDocument::fromJson(bytes);
    if (!doc.isArray()) {
        return {};
    }
    return doc.array().toVariantList();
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
    qInfo() << "neoscope-gui: notifyHidden";
}

void GuiBackend::launchResult(const QVariantMap &result, bool secondary) const
{
    Q_UNUSED(secondary);
    const QVariantMap payload = result.value(QStringLiteral("payload")).toMap();
    const QString exec = payload.value(QStringLiteral("exec")).toString();
    const bool terminal = payload.value(QStringLiteral("terminal")).toBool();
    if (exec.trimmed().isEmpty()) {
        qInfo() << "neoscope-gui: launchResult missing exec";
        return;
    }
    const QByteArray execBytes = exec.toUtf8();
    const bool ok = neoscope_gui_launch(execBytes.constData(), terminal);
    if (ok) {
        // Match Python behavior: hide after launch.
        Q_EMIT const_cast<GuiBackend *>(this)->visibilityChanged(false);
    } else {
        qWarning() << "neoscope-gui: launch failed for" << exec;
    }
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
