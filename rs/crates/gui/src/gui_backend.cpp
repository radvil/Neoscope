#include "gui_backend.h"

#include <QColor>
#include <QCursor>
#include <QDebug>
#include <QGuiApplication>
#include <QLockFile>
#include <QStandardPaths>
#include <atomic>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlContext>
#include <QtConcurrent>
#include <chrono>
#include <QTimer>
#include <QThreadPool>
#include <thread>

extern "C" {
char *neoscope_gui_palette_json();
char *neoscope_gui_search_position();
char *neoscope_gui_search_position_cycle_down();
char *neoscope_gui_search_position_cycle_up();
bool neoscope_gui_animate_search_position();
bool neoscope_gui_persist_search_position(const char *pos);
int neoscope_gui_max_visible_rows();
bool neoscope_gui_animate_search();
bool neoscope_gui_hide_cursor_on_show();
bool neoscope_gui_suicide_on_idle();
int neoscope_gui_respawn_timeout_ms();
int neoscope_gui_search_debounce_ms();
bool neoscope_gui_cycle_colorscheme(int delta);
bool neoscope_gui_colorscheme_live_preview();
bool neoscope_gui_preview_colorscheme(const char *name);
bool neoscope_gui_clear_theme_preview();
bool neoscope_gui_poll_kdeglobals();
quint64 neoscope_gui_config_generation();
char *neoscope_gui_wait_daemon_state_json(qint64 since_seq);
bool neoscope_gui_hide();
char *neoscope_gui_search(const char *query);
char *neoscope_gui_search_stream(const char *query, void (*callback)(void *, const char *), void *userdata);
char *neoscope_gui_search_apps_only(const char *query);
char *neoscope_gui_command_mode_json(const char *query);
char *neoscope_gui_activate(const char *plugin, const char *payload_json, bool secondary);
char *neoscope_gui_launch(const char *exec, bool terminal, const char *window_id, bool secondary);
bool neoscope_gui_action(const char *plugin, const char *action, const char *payload_json);
char *neoscope_gui_keybinding_action(const char *plugin, const char *combo);
char *neoscope_gui_ui_slot_json(const char *plugin, const char *slot);
char *neoscope_gui_global_ui_slot_json(const char *slot);
char *neoscope_gui_window_signature_json();
bool neoscope_gui_wait_for_window_change(const char *baseline_json, int timeout_ms);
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

static std::atomic<bool> g_startupShow{true};

static bool startupShowEnabled()
{
    return g_startupShow.load(std::memory_order_relaxed);
}

struct GuiBackend::SearchStreamCtx {
    GuiBackend *backend;
    quint64 generation;
    bool preserveSelection;
};

GuiBackend::GuiBackend(QObject *parent)
    : QObject(parent)
{
    // Startup: show once so owner can see window even without daemon,
    // unless main() suppressed it after a successful daemon command
    // (toggle/open/hide argv already drove visibility).
    QTimer::singleShot(0, this, [this]() {
        if (!startupShowEnabled()) {
            return;
        }
        m_daemonVisible = true;
        updateIdleExitTimer();
        Q_EMIT visibilityChanged(true);
    });

    m_idleExitTimer = new QTimer(this);
    m_idleExitTimer->setSingleShot(true);
    connect(m_idleExitTimer, &QTimer::timeout, this, [this]() {
        if (!m_daemonVisible && !m_shuttingDown && neoscope_gui_suicide_on_idle()) {
            m_shuttingDown = true;
            QCoreApplication::quit();
        }
    });

    m_searchDebounceTimer = new QTimer(this);
    m_searchDebounceTimer->setSingleShot(true);
    connect(m_searchDebounceTimer, &QTimer::timeout, this, [this]() {
        const QString text = m_pendingSearchText;
        const bool preserve = m_pendingSearchPreserveSelection;
        m_pendingSearchText.clear();
        startFullSearch(text, preserve);
    });

    m_searchPool = new QThreadPool(this);
    m_searchPool->setMaxThreadCount(2);

    // Watch kdeglobals for system palette changes off the Qt main thread.
    m_paletteWatcher = new QFutureWatcher<bool>(this);
    connect(m_paletteWatcher, &QFutureWatcher<bool>::finished, this, [this]() {
        if (m_paletteWatcher->result()) {
            Q_EMIT paletteChanged();
        }
    });
    auto *paletteTimer = new QTimer(this);
    paletteTimer->setInterval(800);
    connect(paletteTimer, &QTimer::timeout, this, [this]() {
        if (!m_paletteWatcher->isRunning()) {
            m_paletteWatcher->setFuture(QtConcurrent::run([]() -> bool {
                return neoscope_gui_poll_kdeglobals();
            }));
        }
    });
    paletteTimer->start();

    // Watch daemon state via long-poll IPC off the Qt main thread so
    // toggle/open/hide/buffer_key wake the GUI immediately without polling lag.
    m_daemonPollWatcher = new QFutureWatcher<QString>(this);
    connect(m_daemonPollWatcher, &QFutureWatcher<QString>::finished, this, [this]() {
        const QString json = m_daemonPollWatcher->result();
        const bool ok = !json.isEmpty() && json != QStringLiteral("{}");
        handleDaemonStateJson(json);
        if (m_shuttingDown) {
            return;
        }
        if (ok) {
            startDaemonStateWatch();
        } else {
            QTimer::singleShot(250, this, [this]() {
                if (!m_shuttingDown) {
                    startDaemonStateWatch();
                }
            });
        }
    });
    startDaemonStateWatch();
}

GuiBackend::~GuiBackend()
{
    m_shuttingDown = true;
    if (m_daemonPollWatcher != nullptr) {
        m_daemonPollWatcher->disconnect(this);
    }
    if (m_paletteWatcher != nullptr) {
        m_paletteWatcher->disconnect(this);
    }
}

void GuiBackend::startDaemonStateWatch()
{
    if (m_shuttingDown || m_daemonPollWatcher == nullptr || m_daemonPollWatcher->isRunning()) {
        return;
    }
    const qint64 sinceSeq = m_lastStateSeq;
    m_daemonPollWatcher->setFuture(QtConcurrent::run([sinceSeq]() -> QString {
        return take_string(neoscope_gui_wait_daemon_state_json(sinceSeq));
    }));
}

void GuiBackend::handleDaemonStateJson(const QString &json)
{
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
    if (obj.contains(QStringLiteral("seq"))) {
        m_lastStateSeq = static_cast<qint64>(obj.value(QStringLiteral("seq")).toDouble(-1));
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
        updateIdleExitTimer();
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
        clearArmedCommand();
        m_daemonVisible = false;
        m_lastSeed.clear();
        m_lastVersion = version;
        updateIdleExitTimer();
        Q_EMIT visibilityChanged(false);
    }
    if (hasInjection) {
        // Daemon already consumed-on-read; deliver flush/timeout text
        // with its submit intent exactly once (BUG-13/BUG-01).
        m_lastSeed = seed;
        m_lastVersion = version;
        Q_EMIT queryInjected(injectedText, injectedSubmit);
    }
}

QString GuiBackend::searchPosition() const
{
    const QString v = take_string(neoscope_gui_search_position());
    return v.isEmpty() ? QStringLiteral("center") : v;
}

QString GuiBackend::searchPositionCycleDown() const
{
    const QString v = take_string(neoscope_gui_search_position_cycle_down());
    return v.isEmpty() ? QStringLiteral("Ctrl+J") : v;
}

QString GuiBackend::searchPositionCycleUp() const
{
    const QString v = take_string(neoscope_gui_search_position_cycle_up());
    return v.isEmpty() ? QStringLiteral("Ctrl+K") : v;
}

bool GuiBackend::animateSearchPosition() const
{
    return neoscope_gui_animate_search_position();
}

bool GuiBackend::persistSearchPosition(const QString &pos)
{
    const QByteArray bytes = pos.toUtf8();
    return neoscope_gui_persist_search_position(bytes.constData());
}

int GuiBackend::maxVisibleRows() const
{
    const int rows = neoscope_gui_max_visible_rows();
    return rows > 0 ? rows : 6;
}

bool GuiBackend::animateSearch() const
{
    return neoscope_gui_animate_search();
}

bool GuiBackend::hideCursorOnShow() const
{
    return neoscope_gui_hide_cursor_on_show();
}

void GuiBackend::setCursorHidden(bool hidden)
{
    if (hidden == m_cursorHidden) {
        return;
    }
    if (hidden) {
        QGuiApplication::setOverrideCursor(QCursor(Qt::BlankCursor));
        m_cursorHidden = true;
    } else {
        QGuiApplication::restoreOverrideCursor();
        m_cursorHidden = false;
    }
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
    const quint64 generation = neoscope_gui_config_generation();
    if (generation != m_uiSlotGeneration) {
        m_uiSlotCache.clear();
        m_uiSlotGeneration = generation;
    }
    const QString cacheKey = plugin + QLatin1Char('\n') + slotName;
    const auto cached = m_uiSlotCache.constFind(cacheKey);
    if (cached != m_uiSlotCache.constEnd()) {
        return cached.value();
    }
    const QByteArray pluginBytes = plugin.toUtf8();
    const QByteArray slotBytes = slotName.toUtf8();
    char *json = neoscope_gui_ui_slot_json(pluginBytes.constData(), slotBytes.constData());
    QVariantMap out;
    if (json != nullptr) {
        const QByteArray bytes(json);
        neoscope_gui_free_string(json);
        const QJsonDocument doc = QJsonDocument::fromJson(bytes);
        if (doc.isObject()) {
            out = doc.object().toVariantMap();
            if (out.value(QStringLiteral("source")).toString().trimmed().isEmpty()) {
                out.clear();
            }
        }
    }
    m_uiSlotCache.insert(cacheKey, out);
    return out;
}

QVariantMap GuiBackend::globalUiSlot(const QString &slot) const
{
    const QString slotName = slot.trimmed();
    if (slotName.isEmpty()) {
        return {};
    }
    const quint64 generation = neoscope_gui_config_generation();
    if (generation != m_uiSlotGeneration) {
        m_uiSlotCache.clear();
        m_uiSlotGeneration = generation;
    }
    const QString cacheKey = QStringLiteral("__global__\n") + slotName;
    const auto cached = m_uiSlotCache.constFind(cacheKey);
    if (cached != m_uiSlotCache.constEnd()) {
        return cached.value();
    }
    const QByteArray slotBytes = slotName.toUtf8();
    char *json = neoscope_gui_global_ui_slot_json(slotBytes.constData());
    QVariantMap out;
    if (json != nullptr) {
        const QByteArray bytes(json);
        neoscope_gui_free_string(json);
        const QJsonDocument doc = QJsonDocument::fromJson(bytes);
        if (doc.isObject()) {
            out = doc.object().toVariantMap();
            if (out.value(QStringLiteral("source")).toString().trimmed().isEmpty()) {
                out.clear();
            }
        }
    }
    m_uiSlotCache.insert(cacheKey, out);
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

static QVariantList parseSearchResultsJson(const QByteArray &bytes)
{
    const QJsonDocument doc = QJsonDocument::fromJson(bytes);
    if (!doc.isArray()) {
        return {};
    }
    return doc.array().toVariantList();
}

// Runs on the search worker thread per streamed line (T9). Drops chunks
// from superseded generations, forwards plugin/apps chunks to QML via
// searchChunkReady (queued to the GUI thread), and leaves the final
// line to the watcher, which emits searchResultsReady.
void GuiBackend::searchStreamTrampoline(void *userdata, const char *line)
{
    auto *ctx = static_cast<SearchStreamCtx *>(userdata);
    if (ctx == nullptr || line == nullptr) {
        return;
    }
    if (ctx->generation != ctx->backend->currentSearchGeneration()) {
        return;
    }
    const QJsonDocument doc = QJsonDocument::fromJson(QByteArray(line));
    if (!doc.isObject()) {
        return;
    }
    const QJsonObject obj = doc.object();
    if (obj.value(QStringLiteral("final")).toBool(false)) {
        return;
    }
    if (obj.contains(QStringLiteral("plugin"))) {
        ctx->backend->searchChunkReady(obj.value(QStringLiteral("items")).toArray().toVariantList(),
                                       obj.value(QStringLiteral("plugin")).toString(),
                                       ctx->preserveSelection);
    } else if (obj.contains(QStringLiteral("results"))) {
        ctx->backend->searchChunkReady(obj.value(QStringLiteral("results")).toArray().toVariantList(),
                                       QString(), ctx->preserveSelection);
    }
}

QVariantList GuiBackend::searchStreamingBlocking(const QString &text, SearchStreamCtx *ctx)
{
    const auto started = std::chrono::steady_clock::now();
    const QByteArray q = text.toUtf8();
    char *json = neoscope_gui_search_stream(q.constData(), &GuiBackend::searchStreamTrampoline, ctx);
    if (json == nullptr) {
        return {};
    }
    const QByteArray bytes(json);
    neoscope_gui_free_string(json);
    const QVariantList results = parseSearchResultsJson(bytes);
    if (timingLoggingEnabled()) {
        const double ms = std::chrono::duration<double, std::milli>(
                              std::chrono::steady_clock::now() - started)
                              .count();
        qInfo() << QStringLiteral("[timing] gui search stream elapsed=%1ms results=%2")
                       .arg(ms, 0, 'f', 2)
                       .arg(results.size());
    }
    return results;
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

    const QVariantList results = parseSearchResultsJson(bytes);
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

void GuiBackend::startSearchNow(const QString &text, bool preserveSelection)
{
    const quint64 generation = bumpSearchGeneration();
    const QString trimmed = text.trimmed();
    // Progressive apps-first staged flow (P0-4c): only for a fresh query
    // (preserving refresh, empty text, and command mode go straight to
    // the full search, as before).
    const bool stageApps = !preserveSelection && !trimmed.isEmpty()
        && !trimmed.startsWith(QLatin1Char('/'));
    runSearchStage(generation, text, preserveSelection, stageApps, stageApps);
}

void GuiBackend::startFullSearch(const QString &text, bool preserveSelection)
{
    // Debounce elapsed: fetch full results under the generation the
    // per-keystroke apps stages already use. No bump here: a newer
    // keystroke bumps the generation, superseding this stage, and
    // re-arms the debounce timer for its own full search.
    runSearchStage(currentSearchGeneration(), text, preserveSelection, false, false);
}

void GuiBackend::searchAsync(const QString &text, bool preserveSelection)
{
    if (!preserveSelection) {
        clearArmedCommand();
    }

    if (m_searchDebounceTimer && m_searchDebounceTimer->isActive()) {
        m_searchDebounceTimer->stop();
    }

    const QString trimmed = text.trimmed();
    const int debounceMs = neoscope_gui_search_debounce_ms();
    const bool debounce = debounceMs > 0 && !preserveSelection && !trimmed.isEmpty()
        && !trimmed.startsWith(QLatin1Char('/'));

    if (!debounce) {
        m_pendingSearchText.clear();
        startSearchNow(text, preserveSelection);
        return;
    }

    m_pendingSearchText = text;
    m_pendingSearchPreserveSelection = preserveSelection;
    // Apps stage runs at once on every keystroke (the generation bump
    // supersedes any in-flight stage); only the full plugin search waits
    // for the debounce timer (T4).
    const quint64 generation = bumpSearchGeneration();
    runSearchStage(generation, text, preserveSelection, true, false);
    m_searchDebounceTimer->start(debounceMs);
}

void GuiBackend::runSearchStage(quint64 generation, const QString &text,
                                bool preserveSelection, bool appsOnly,
                                bool chainFullAfterApps)
{
    if (!appsOnly) {
        // Streaming full stage (T9): chunks reach QML as each plugin
        // finishes; the watcher emits the final list on completion.
        auto *ctx = new SearchStreamCtx{this, generation, preserveSelection};
        auto *watcher = new QFutureWatcher<QVariantList>(this);
        connect(watcher, &QFutureWatcher<QVariantList>::finished, this,
                [this, watcher, generation, preserveSelection, ctx]() {
                    const QVariantList results = watcher->result();
                    watcher->deleteLater();
                    delete ctx;
                    if (generation != currentSearchGeneration()) {
                        return;
                    }
                    Q_EMIT searchResultsReady(results, preserveSelection, false);
                });
        QFuture<QVariantList> future = QtConcurrent::run(
            m_searchPool,
            [text, ctx]() { return searchStreamingBlocking(text, ctx); });
        watcher->setFuture(future);
        return;
    }
    auto *watcher = new QFutureWatcher<QVariantList>(this);
    connect(watcher, &QFutureWatcher<QVariantList>::finished, this,
            [this, watcher, generation, text, preserveSelection, appsOnly, chainFullAfterApps]() {
                const QVariantList results = watcher->result();
                watcher->deleteLater();
                // Drop outdated responses: only the latest request applies.
                if (generation != currentSearchGeneration()) {
                    return;
                }
                Q_EMIT searchResultsReady(results, preserveSelection, appsOnly);
                if (appsOnly && chainFullAfterApps) {
                    // Apps are on screen; now fetch the full results under
                    // the same generation (a newer request supersedes both).
                    // Debounced per-keystroke apps stages pass false: their
                    // full search runs only when the debounce timer fires.
                    runSearchStage(generation, text, preserveSelection, false, false);
                }
            });
    QFuture<QVariantList> future = QtConcurrent::run(
        m_searchPool,
        [text, appsOnly]() { return searchBlocking(text, appsOnly); });
    watcher->setFuture(future);
}

void GuiBackend::cancelSearches()
{
    if (m_searchDebounceTimer && m_searchDebounceTimer->isActive()) {
        m_searchDebounceTimer->stop();
    }
    m_pendingSearchText.clear();
    bumpSearchGeneration();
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

void GuiBackend::activateActionAsync(const QVariantMap &result, const QString &action, int rowIndex)
{
    if (m_actionInFlight || action.trimmed().isEmpty()) {
        return;
    }
    const QString plugin = result.value(QStringLiteral("plugin")).toString().trimmed();
    if (plugin.isEmpty()) {
        return;
    }
    m_actionInFlight = true;
    const QVariantMap payload = result.value(QStringLiteral("payload")).toMap();
    const QJsonObject payloadObj = QJsonObject::fromVariantMap(payload);
    const QByteArray payloadJson = QJsonDocument(payloadObj).toJson(QJsonDocument::Compact);
    const QByteArray pluginBytes = plugin.toUtf8();
    const QByteArray actionBytes = action.toUtf8();
    auto *watcher = new QFutureWatcher<bool>(this);
    connect(watcher, &QFutureWatcher<bool>::finished, this,
            [this, watcher, plugin, action, rowIndex]() {
                const bool ok = watcher->result();
                watcher->deleteLater();
                m_actionInFlight = false;
                if (!ok) {
                    qWarning() << "neoscope-gui: action failed for" << plugin << action;
                }
                Q_EMIT actionFinished(ok, rowIndex);
            });
    watcher->setFuture(QtConcurrent::run(
        [pluginBytes, actionBytes, payloadJson]() {
            return neoscope_gui_action(pluginBytes.constData(), actionBytes.constData(),
                                       payloadJson.constData());
        }));
}

void GuiBackend::notifyHidden()
{
    clearArmedCommand();
    m_daemonVisible = false;
    updateIdleExitTimer();
    Q_UNUSED(QtConcurrent::run([]() { neoscope_gui_hide(); }));
    qInfo() << "neoscope-gui: notifyHidden";
}

void GuiBackend::updateIdleExitTimer()
{
    if (m_idleExitTimer == nullptr) {
        return;
    }
    if (m_daemonVisible || m_shuttingDown || !neoscope_gui_suicide_on_idle()) {
        m_idleExitTimer->stop();
        return;
    }
    m_idleExitTimer->start(neoscope_gui_respawn_timeout_ms());
}

void GuiBackend::clearArmedCommand()
{
    m_confirmPlugin.clear();
    m_confirmRowIndex = -1;
    m_confirmOriginalPayloadJson.clear();
    m_confirmPayloadJson.clear();
}

static QByteArray jsonValueToCompactUtf8(const QJsonValue &val)
{
    if (val.isObject()) {
        return QJsonDocument(val.toObject()).toJson(QJsonDocument::Compact);
    }
    if (val.isArray()) {
        return QJsonDocument(val.toArray()).toJson(QJsonDocument::Compact);
    }
    // Wrap scalar/null in an array and strip '[' ']' so any JSON value is valid.
    const QByteArray wrapped = QJsonDocument(QJsonArray{val}).toJson(QJsonDocument::Compact);
    if (wrapped.size() >= 2) {
        return wrapped.mid(1, wrapped.size() - 2);
    }
    return QByteArrayLiteral("{}");
}

static QByteArray canonicalRowPayloadJson(const QVariantMap &payload)
{
    QJsonObject obj = QJsonObject::fromVariantMap(payload);
    obj.remove(QStringLiteral("armed"));
    return QJsonDocument(obj).toJson(QJsonDocument::Compact);
}

static QString launchCompletion(const QVariantMap &launch)
{
    return launch.value(QStringLiteral("completion")).toString().trimmed().toLower();
}

static int launchIntMs(const QVariantMap &launch, const QString &key, int fallback)
{
    bool ok = false;
    const int value = launch.value(key).toInt(&ok);
    return ok && value > 0 ? value : fallback;
}

static void waitForLaunchCompletion(const QVariantMap &launch, const QString &baseline,
                                    bool focusedExisting)
{
    if (focusedExisting) {
        return;
    }
    const QString completion = launchCompletion(launch);
    if (completion == QStringLiteral("timed")) {
        const int ms = launchIntMs(launch, QStringLiteral("durationMs"), 800);
        std::this_thread::sleep_for(std::chrono::milliseconds(ms));
    } else if (completion == QStringLiteral("window")) {
        const int timeout = launchIntMs(launch, QStringLiteral("timeoutMs"), 5000);
        const QByteArray baselineBytes = baseline.toUtf8();
        neoscope_gui_wait_for_window_change(baselineBytes.constData(), timeout);
    }
}

QVariantMap GuiBackend::launchBlocking(const QVariantMap &result, bool secondary, int rowIndex,
                                        const QString &confirmPlugin, int confirmRowIndex,
                                        const QByteArray &confirmOriginalPayloadJson,
                                        const QByteArray &confirmPayloadJson)
{
    const QVariantMap payload = result.value(QStringLiteral("payload")).toMap();
    const QVariantMap launch = result.value(QStringLiteral("launch")).toMap();
    const bool waitForWindow = launchCompletion(launch) == QStringLiteral("window");
    const QString baseline = waitForWindow
        ? take_string(neoscope_gui_window_signature_json())
        : QString();

    const QString exec = payload.value(QStringLiteral("exec")).toString();
    const bool terminal = payload.value(QStringLiteral("terminal")).toBool();
    const QString windowId = payload.value(QStringLiteral("windowId")).toString();
    if (!exec.trimmed().isEmpty()) {
        const QByteArray execBytes = exec.toUtf8();
        const QByteArray windowIdBytes = windowId.toUtf8();
        const QString launchJson = take_string(neoscope_gui_launch(
            execBytes.constData(), terminal, windowIdBytes.constData(), secondary));
        const QJsonDocument launchDoc = QJsonDocument::fromJson(launchJson.toUtf8());
        const QJsonObject launchObj = launchDoc.isObject() ? launchDoc.object() : QJsonObject();
        if (launchObj.value(QStringLiteral("ok")).toBool(false)) {
            const bool focusedExisting =
                launchObj.value(QStringLiteral("focused")).toBool(false);
            waitForLaunchCompletion(launch, baseline, focusedExisting);
            return {{"ok", true}, {"_hide", true}};
        }
        const QString err = launchObj.value(QStringLiteral("error"))
                                .toString(QStringLiteral("launch failed"));
        qWarning() << "neoscope-gui: launch failed for" << exec << err;
        return {{"ok", false}, {"error", err}};
    }

    const QString plugin = result.value(QStringLiteral("plugin")).toString().trimmed();
    if (!plugin.isEmpty()) {
        const QByteArray originalPayloadJson = canonicalRowPayloadJson(payload);
        const bool isConfirming = !confirmPlugin.isEmpty()
            && confirmPlugin == plugin
            && confirmRowIndex == rowIndex
            && confirmOriginalPayloadJson == originalPayloadJson;
        const QByteArray payloadJson = isConfirming
            ? confirmPayloadJson
            : QJsonDocument(QJsonObject::fromVariantMap(payload)).toJson(QJsonDocument::Compact);
        const QByteArray pluginBytes = plugin.toUtf8();
        const QString json = take_string(neoscope_gui_activate(
            pluginBytes.constData(), payloadJson.constData(), secondary));
        const QJsonDocument doc = QJsonDocument::fromJson(json.toUtf8());
        const QJsonObject obj = doc.isObject() ? doc.object() : QJsonObject();
        if (!obj.value(QStringLiteral("ok")).toBool(false)) {
            const QString err =
                obj.value(QStringLiteral("error")).toString(QStringLiteral("plugin activation failed"));
            qWarning() << "neoscope-gui: activate failed for plugin" << plugin << err;
            return {{"ok", false}, {"error", err}};
        }

        const QJsonObject resObj = obj.value(QStringLiteral("result")).toObject();
        if (resObj.value(QStringLiteral("confirm")).isObject()) {
            const QJsonObject confirmObj = resObj.value(QStringLiteral("confirm")).toObject();
            const QString message = confirmObj.value(QStringLiteral("message"))
                                        .toString(QStringLiteral("Press Enter again to confirm"));
            const QByteArray nextPayloadJson =
                jsonValueToCompactUtf8(confirmObj.value(QStringLiteral("payload")));
            return {
                {"ok", true},
                {"armed", true},
                {"message", message},
                {"_confirmPlugin", plugin},
                {"_confirmRowIndex", rowIndex},
                {"_confirmOriginalPayloadJson", originalPayloadJson},
                {"_confirmPayloadJson", nextPayloadJson},
            };
        }

        if (resObj.contains(QStringLiteral("ok")) && !resObj.value(QStringLiteral("ok")).toBool(true)) {
            const QString err =
                resObj.value(QStringLiteral("error")).toString(QStringLiteral("plugin activation failed"));
            qWarning() << "neoscope-gui: activate returned error for plugin" << plugin << err;
            return {{"ok", false}, {"error", err}};
        }

        const QJsonArray guiEffects = obj.value(QStringLiteral("guiEffects")).toArray();
        for (const QJsonValue &effectValue : guiEffects) {
            const QJsonObject effectObj = effectValue.toObject();
            if (effectObj.value(QStringLiteral("type")).toString() == QStringLiteral("set_query")) {
                const QString query = effectObj.value(QStringLiteral("query")).toString();
                if (!query.trimmed().isEmpty()) {
                    return {{"ok", true}, {"setQuery", query}};
                }
            }
        }

        waitForLaunchCompletion(launch, baseline, false);
        return {{"ok", true}, {"_hide", true}};
    }

    qInfo() << "neoscope-gui: launchResult missing exec/plugin";
    return {{"ok", false}, {"error", QStringLiteral("missing exec/plugin")}};
}

void GuiBackend::launchResultAsync(const QVariantMap &result, bool secondary, int rowIndex)
{
    if (m_launchInFlight) {
        return;
    }
    m_launchInFlight = true;
    // Snapshot armed/confirm state and capture the search generation:
    // the worker operates only on these copies, and the finished handler
    // applies state back only if no newer search superseded this launch
    // (typing already cleared pending confirmations via searchAsync).
    const QString confirmPlugin = m_confirmPlugin;
    const int confirmRowIndex = m_confirmRowIndex;
    const QByteArray confirmOriginalPayloadJson = m_confirmOriginalPayloadJson;
    const QByteArray confirmPayloadJson = m_confirmPayloadJson;
    const quint64 generation = currentSearchGeneration();
    auto *watcher = new QFutureWatcher<QVariantMap>(this);
    connect(watcher, &QFutureWatcher<QVariantMap>::finished, this,
            [this, watcher, generation, rowIndex]() {
                QVariantMap res = watcher->result();
                watcher->deleteLater();
                m_launchInFlight = false;
                const bool hide = res.take(QStringLiteral("_hide")).toBool();
                const QString newConfirmPlugin = res.take(QStringLiteral("_confirmPlugin")).toString();
                const int newConfirmRowIndex =
                    res.contains(QStringLiteral("_confirmRowIndex"))
                        ? res.take(QStringLiteral("_confirmRowIndex")).toInt()
                        : -1;
                const QByteArray newConfirmOriginalPayloadJson =
                    res.take(QStringLiteral("_confirmOriginalPayloadJson")).toByteArray();
                const QByteArray newConfirmPayloadJson =
                    res.take(QStringLiteral("_confirmPayloadJson")).toByteArray();
                if (generation == currentSearchGeneration()) {
                    m_confirmPlugin = newConfirmPlugin;
                    m_confirmRowIndex = newConfirmRowIndex;
                    m_confirmOriginalPayloadJson = newConfirmOriginalPayloadJson;
                    m_confirmPayloadJson = newConfirmPayloadJson;
                }
                if (hide) {
                    Q_UNUSED(QtConcurrent::run([]() { neoscope_gui_hide(); }));
                    m_daemonVisible = false;
                    updateIdleExitTimer();
                    Q_EMIT visibilityChanged(false);
                }
                Q_EMIT launchFinished(res, rowIndex);
            });
    watcher->setFuture(QtConcurrent::run(
        [result, secondary, rowIndex, confirmPlugin, confirmRowIndex, confirmOriginalPayloadJson,
         confirmPayloadJson]() {
            return launchBlocking(result, secondary, rowIndex,
                                  confirmPlugin, confirmRowIndex, confirmOriginalPayloadJson,
                                  confirmPayloadJson);
        }));
}

void GuiBackend::cycleColorscheme(int delta)
{
    if (neoscope_gui_cycle_colorscheme(delta)) {
        Q_EMIT paletteChanged();
    }
}

bool GuiBackend::colorschemeLivePreview() const
{
    return neoscope_gui_colorscheme_live_preview();
}

void GuiBackend::previewColorscheme(const QString &name)
{
    const QByteArray bytes = name.toUtf8();
    neoscope_gui_preview_colorscheme(bytes.constData());
    Q_EMIT paletteChanged();
}

void GuiBackend::clearColorschemePreview()
{
    if (neoscope_gui_clear_theme_preview()) {
        Q_EMIT paletteChanged();
    }
}

extern "C" bool try_single_instance_lock()
{
    // Leaked for the process lifetime: QLockFile holds an advisory lock
    // released by the OS at exit (even SIGKILL), so no stale-lock cleanup.
    static QLockFile *lock = nullptr;
    if (lock != nullptr) {
        return true;
    }
    const QString path = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation)
        + QStringLiteral("/neoscope-gui.lock");
    lock = new QLockFile(path);
    return lock->tryLock(0);
}

extern "C" void set_startup_show(bool show)
{
    g_startupShow.store(show, std::memory_order_relaxed);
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
