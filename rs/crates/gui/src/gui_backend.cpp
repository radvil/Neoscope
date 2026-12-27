#include "gui_backend.h"

#include <QColor>
#include <QDebug>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlContext>
#include <QTimer>

extern "C" {
char *neoscope_gui_palette_json();
char *neoscope_gui_search_position();
int neoscope_gui_max_visible_rows();
bool neoscope_gui_cycle_colorscheme(int delta);
bool neoscope_gui_poll_kdeglobals();
char *neoscope_gui_search(const char *query);
bool neoscope_gui_launch(const char *exec, bool terminal);
void neoscope_gui_free_string(char *s);
}

static QString take_string(char *s)
{
    if (s == nullptr) {
        return QString();
    }
    const QString out = QString::fromUtf8(s);
    neoscope_gui_free_string(s);
    return out;
}

GuiBackend::GuiBackend(QObject *parent)
    : QObject(parent)
{
    // Show on startup (P6-T01/T02). Real visibility control comes later.
    QTimer::singleShot(0, this, [this]() {
        Q_EMIT visibilityChanged(true);
    });

    // Watch kdeglobals for system palette changes.
    auto *timer = new QTimer(this);
    timer->setInterval(800);
    connect(timer, &QTimer::timeout, this, [this]() {
        if (neoscope_gui_poll_kdeglobals()) {
            Q_EMIT paletteChanged();
        }
    });
    timer->start();
}

QString GuiBackend::searchPosition() const
{
    const QString v = take_string(neoscope_gui_search_position());
    return v.isEmpty() ? QStringLiteral("center") : v;
}

int GuiBackend::maxVisibleRows() const
{
    const int rows = neoscope_gui_max_visible_rows();
    return rows > 0 ? rows : 6;
}

QVariantMap GuiBackend::currentPalette() const
{
    const QString json = take_string(neoscope_gui_palette_json());
    const QJsonDocument doc = QJsonDocument::fromJson(json.toUtf8());
    if (!doc.isObject()) {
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
    QVariantMap p = doc.object().toVariantMap();
    // Theme.qml reads pal.border.r/g/b, so provide a QColor.
    const QString border = p.value(QStringLiteral("border")).toString();
    if (!border.isEmpty()) {
        p.insert(QStringLiteral("border"), QColor(border));
    }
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
    if (neoscope_gui_cycle_colorscheme(delta)) {
        Q_EMIT paletteChanged();
    }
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
