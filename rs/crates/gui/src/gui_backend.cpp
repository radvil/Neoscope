#include "gui_backend.h"

#include <QColor>
#include <QDebug>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlContext>
#include <QtConcurrent>
#include <chrono>
#include <QTimer>
#include <QThreadPool>

extern "C" {
char *neoscope_gui_palette_json();
char *neoscope_gui_search_position();
int neoscope_gui_max_visible_rows();
bool neoscope_gui_cycle_colorscheme(int delta);
bool neoscope_gui_poll_kdeglobals();
char *neoscope_gui_daemon_state_json();
bool neoscope_gui_hide();
char *neoscope_gui_search(const char *query);
char *neoscope_gui_search_apps_only(const char *query);
char *neoscope_gui_command_mode_json(const char *query);
bool neoscope_gui_launch(const char *exec, bool terminal);
bool neoscope_gui_activate(const char *plugin, const char *payload_json, bool secondary);
bool neoscope_gui_action(const char *plugin, const char *action, const char *payload_json);
char *neoscope_gui_keybinding_action(const char *plugin, const char *combo);
char *neoscope_gui_ui_slot_json(const char *plugin, const char *slot);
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
    // Startup: show once so owner can see window even without daemon.
    QTimer::singleShot(0, this, [this]() {
        Q_EMIT visibilityChanged(true);
    });

    // Watch kdeglobals for system palette changes.
    auto *paletteTimer = new QTimer(this);
    paletteTimer->setInterval(800);
    connect(paletteTimer, &QTimer::timeout, this, [this]() {
        if (neoscope_gui_poll_kdeglobals()) {
            Q_EMIT paletteChanged();
        }
    });
    paletteTimer->start();

    // Poll daemon state for open/toggle/hide/seed.
    auto *daemonTimer = new QTimer(this);
    daemonTimer->setInterval(250);
    connect(daemonTimer, &QTimer::timeout, this, [this]() {
        const QString json = take_string(neoscope_gui_daemon_state_json());
        if (json.isEmpty() || json == QStringLiteral("{}")) {
            return;
        }
        const QJsonDocument doc = QJsonDocument::fromJson(json.toUtf8());
        if (!doc.isObject()) {
            return;
        }
        const QJsonObject obj = doc.object();
        if (!obj.value(QStringLiteral("ok")).toBool(false)) {
            return;
        }
        const bool visible = obj.value(QStringLiteral("visible")).toBool(false);
        const QString seed = obj.value(QStringLiteral("seed")).toString();
        const qint64 version = static_cast<qint64>(obj.value(QStringLiteral("version")).toDouble(0));
        const QString buffer = obj.value(QStringLiteral("buffer")).toString();
        const bool submitPending = obj.value(QStringLiteral("submitPending")).toBool(false);
        const bool hasInjection = obj.value(QStringLiteral("hasInjection")).toBool(false);
        const QString injectedText = obj.value(QStringLiteral("injectedText")).toString();
        const bool injectedSubmit = obj.value(QStringLiteral("injectedSubmit")).toBool(false);

        if (visible && (!m_daemonVisible || seed != m_lastSeed || version != m_lastVersion)) {
            const bool firstSync = !m_daemonVisible;
            const bool versionChanged = (version != m_lastVersion);
            m_daemonVisible = true;
            m_lastSeed = seed;
            m_lastVersion = version;
            Q_EMIT visibilityChanged(true);
            // Prefer live buffer text when buffer-key updated version; keep seed on first
            // open when no buffered text exists (initial version is 0).
            // A flushed injection (below) supersedes this poll's buffer/seed.
            const bool bufferUpdate = versionChanged && (!firstSync || !buffer.isEmpty());
            if (hasInjection) {
                // Emitted after this block, once.
            } else if (bufferUpdate) {
                Q_EMIT queryInjected(buffer, submitPending);
            } else {
                Q_EMIT queryInjected(seed, false);
            }
        } else if (!visible && m_daemonVisible) {
            m_daemonVisible = false;
            m_lastSeed.clear();
            m_lastVersion = version;
            Q_EMIT visibilityChanged(false);
        }
        if (hasInjection) {
            // Daemon already consumed-on-read; deliver flush/timeout text
            // with its submit intent exactly once (BUG-13/BUG-01).
            m_lastSeed = seed;
            m_lastVersion = version;
            Q_EMIT queryInjected(injectedText, injectedSubmit);
        }
    });
    daemonTimer->start();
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
    const QString border = p.value(QStringLiteral("border")).toString();
    if (!border.isEmpty()) {
        p.insert(QStringLiteral("border"), QColor(border));
    }
    return p;
}

QVariantMap GuiBackend::uiSlotForResult(const QVariantMap &result, const QString &slot) const
{
    const QString plugin = result.value(QStringLiteral("plugin")).toString().trimmed();
    const QString slotName = slot.trimmed();
    if (plugin.isEmpty() || slotName.isEmpty()) {
        return {};
    }
    const QByteArray pluginBytes = plugin.toUtf8();
    const QByteArray slotBytes = slotName.toUtf8();
    char *json = neoscope_gui_ui_slot_json(pluginBytes.constData(), slotBytes.constData());
    if (json == nullptr) {
        return {};
    }
    const QByteArray bytes(json);
    neoscope_gui_free_string(json);
    const QJsonDocument doc = QJsonDocument::fromJson(bytes);
    if (!doc.isObject()) {
        return {};
    }
    const QVariantMap out = doc.object().toVariantMap();
    if (out.value(QStringLiteral("source")).toString().trimmed().isEmpty()) {
        return {};
    }
    return out;
}

bool GuiBackend::timingLoggingEnabled()
{
    // NEO_SCOPE_DEBUG_TIMING=1/true/yes (read once per process).
    static const bool enabled = []() {
        const QString v = qEnvironmentVariable("NEO_SCOPE_DEBUG_TIMING").trimmed().toLower();
        return v == QStringLiteral("1") || v == QStringLiteral("true")
            || v == QStringLiteral("yes");
    }();
    return enabled;
}

bool GuiBackend::timingEnabled() const
{
    return timingLoggingEnabled();
}

QVariantList GuiBackend::searchBlocking(const QString &text, bool appsOnly)
{
    const auto started = std::chrono::steady_clock::now();
    const QByteArray q = text.toUtf8();
    char *json = appsOnly ? neoscope_gui_search_apps_only(q.constData())
                          : neoscope_gui_search(q.constData());
    if (json == nullptr) {
        return {};
    }
    const QByteArray bytes(json);
    neoscope_gui_free_string(json);

    const QJsonDocument doc = QJsonDocument::fromJson(bytes);
    if (!doc.isArray()) {
        return {};
    }
    const QVariantList results = doc.array().toVariantList();
    if (timingLoggingEnabled()) {
        const double ms = std::chrono::duration<double, std::milli>(
                              std::chrono::steady_clock::now() - started)
                              .count();
        qInfo() << QStringLiteral("[timing] gui search appsOnly=%1 elapsed=%2ms results=%3")
                       .arg(appsOnly)
                       .arg(ms, 0, 'f', 2)
                       .arg(results.size());
    }
    return results;
}

QVariantList GuiBackend::search(const QString &text) const
{
    return searchBlocking(text, false);
}

void GuiBackend::searchAsync(const QString &text, bool preserveSelection)
{
    const quint64 generation = ++m_searchGeneration;
    const QString trimmed = text.trimmed();
    // Progressive apps-first staged flow (P0-4c): only for a fresh query
    // (preserving refresh, empty text, and command mode go straight to
    // the full search, as before).
    const bool stageApps = !preserveSelection && !trimmed.isEmpty()
        && !trimmed.startsWith(QLatin1Char('/'));
    runSearchStage(generation, text, preserveSelection, stageApps);
}

void GuiBackend::runSearchStage(quint64 generation, const QString &text,
                                bool preserveSelection, bool appsOnly)
{
    auto *watcher = new QFutureWatcher<QVariantList>(this);
    connect(watcher, &QFutureWatcher<QVariantList>::finished, this,
            [this, watcher, generation, text, preserveSelection, appsOnly]() {
                const QVariantList results = watcher->result();
                watcher->deleteLater();
                // Drop outdated responses: only the latest request applies.
                if (generation != m_searchGeneration) {
                    return;
                }
                Q_EMIT searchResultsReady(results, preserveSelection, appsOnly);
                if (appsOnly) {
                    // Apps are on screen; now fetch the full results under
                    // the same generation (a newer request supersedes both).
                    runSearchStage(generation, text, preserveSelection, false);
                }
            });
    QFuture<QVariantList> future = QtConcurrent::run(
        QThreadPool::globalInstance(),
        [text, appsOnly]() { return searchBlocking(text, appsOnly); });
    watcher->setFuture(future);
}

void GuiBackend::cancelSearches()
{
    ++m_searchGeneration;
}

QVariantMap GuiBackend::commandModeForQuery(const QString &text) const
{
    const QByteArray q = text.toUtf8();
    char *json = neoscope_gui_command_mode_json(q.constData());
    if (json == nullptr) {
        return {};
    }
    const QByteArray bytes(json);
    neoscope_gui_free_string(json);
    const QJsonDocument doc = QJsonDocument::fromJson(bytes);
    if (!doc.isObject()) {
        return {};
    }
    return doc.object().toVariantMap();
}

QString GuiBackend::keybindingAction(const QVariantMap &result, const QString &combo) const
{
    const QString plugin = result.value(QStringLiteral("plugin")).toString().trimmed();
    if (plugin.isEmpty() || combo.trimmed().isEmpty()) {
        return QString();
    }
    const QByteArray pluginBytes = plugin.toUtf8();
    const QByteArray comboBytes = combo.toUtf8();
    char *json = neoscope_gui_keybinding_action(pluginBytes.constData(), comboBytes.constData());
    if (json == nullptr) {
        return QString();
    }
    const QString out = QString::fromUtf8(json);
    neoscope_gui_free_string(json);
    return out.trimmed();
}

bool GuiBackend::activateAction(const QVariantMap &result, const QString &action) const
{
    if (action.trimmed().isEmpty()) {
        return false;
    }
    const QString plugin = result.value(QStringLiteral("plugin")).toString().trimmed();
    if (plugin.isEmpty()) {
        return false;
    }
    const QVariantMap payload = result.value(QStringLiteral("payload")).toMap();
    const QJsonObject payloadObj = QJsonObject::fromVariantMap(payload);
    const QByteArray payloadJson = QJsonDocument(payloadObj).toJson(QJsonDocument::Compact);
    const QByteArray pluginBytes = plugin.toUtf8();
    const QByteArray actionBytes = action.toUtf8();
    const bool ok = neoscope_gui_action(pluginBytes.constData(), actionBytes.constData(),
                                        payloadJson.constData());
    if (!ok) {
        qWarning() << "neoscope-gui: action failed for" << plugin << action;
    }
    return ok;
}

void GuiBackend::notifyHidden()
{
    m_daemonVisible = false;
    neoscope_gui_hide();
    qInfo() << "neoscope-gui: notifyHidden";
}

void GuiBackend::launchResult(const QVariantMap &result, bool secondary) const
{
    const QVariantMap payload = result.value(QStringLiteral("payload")).toMap();
    const QString exec = payload.value(QStringLiteral("exec")).toString();
    const bool terminal = payload.value(QStringLiteral("terminal")).toBool();
    if (!exec.trimmed().isEmpty()) {
        const QByteArray execBytes = exec.toUtf8();
        const bool ok = neoscope_gui_launch(execBytes.constData(), terminal);
        if (ok) {
            neoscope_gui_hide();
            Q_EMIT const_cast<GuiBackend *>(this)->visibilityChanged(false);
            const_cast<GuiBackend *>(this)->m_daemonVisible = false;
        } else {
            qWarning() << "neoscope-gui: launch failed for" << exec;
        }
        return;
    }

    const QString plugin = result.value(QStringLiteral("plugin")).toString().trimmed();
    if (!plugin.isEmpty()) {
        const QJsonObject payloadObj = QJsonObject::fromVariantMap(payload);
        const QByteArray payloadJson = QJsonDocument(payloadObj).toJson(QJsonDocument::Compact);
        const QByteArray pluginBytes = plugin.toUtf8();
        const bool ok = neoscope_gui_activate(pluginBytes.constData(), payloadJson.constData(),
                                              secondary);
        if (ok) {
            neoscope_gui_hide();
            Q_EMIT const_cast<GuiBackend *>(this)->visibilityChanged(false);
            const_cast<GuiBackend *>(this)->m_daemonVisible = false;
        } else {
            qWarning() << "neoscope-gui: activate failed for plugin" << plugin;
        }
        return;
    }

    qInfo() << "neoscope-gui: launchResult missing exec/plugin";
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
