#pragma once

#include <QFutureWatcher>
#include <QHash>
#include <QObject>
#include <QThreadPool>
#include <QVariant>
#include <QString>
#include <QVariantList>
#include <QVariantMap>
#include <QQmlApplicationEngine>
#include <QTimer>
#include <atomic>

class GuiBackend final : public QObject
{
    Q_OBJECT

public:
    explicit GuiBackend(QObject *parent = nullptr);
    ~GuiBackend() override;

    Q_INVOKABLE QString searchPosition() const;
    Q_INVOKABLE QString searchPositionCycleDown() const;
    Q_INVOKABLE QString searchPositionCycleUp() const;
    Q_INVOKABLE bool animateSearchPosition() const;
    Q_INVOKABLE bool persistSearchPosition(const QString &pos);
    Q_INVOKABLE int desktopCount() const;
    Q_INVOKABLE int currentDesktop() const;
    Q_INVOKABLE bool openAppOnDesktop() const;
    Q_INVOKABLE int maxVisibleRows() const;
    Q_INVOKABLE bool animateSearch() const;
    Q_INVOKABLE bool hideCursorOnShow() const;
    Q_INVOKABLE void setCursorHidden(bool hidden);
    Q_INVOKABLE QVariantMap currentPalette() const;
    Q_INVOKABLE QVariantMap uiSlotForResult(const QVariantMap &result, const QString &slot) const;
    Q_INVOKABLE QVariantList search(const QString &text) const;
    Q_INVOKABLE bool timingEnabled() const;
    Q_INVOKABLE void searchAsync(const QString &text, bool preserveSelection);
    Q_INVOKABLE void cancelSearches();
    Q_INVOKABLE QVariantMap commandModeForQuery(const QString &text) const;
    Q_INVOKABLE QString keybindingAction(const QVariantMap &result, const QString &combo) const;
    // Async (T6): launch/activate/action/command run off the UI thread;
    // completion arrives via launchFinished/actionFinished with the row
    // index captured at submit time. Duplicate submits while a launch or
    // action is in flight are ignored.
    Q_INVOKABLE void activateActionAsync(const QVariantMap &result, const QString &action, int rowIndex);
    Q_INVOKABLE void notifyHidden();
    Q_INVOKABLE void launchResultAsync(const QVariantMap &result, bool secondary, int rowIndex, int targetDesktop = 0);
    Q_INVOKABLE void cycleColorscheme(int delta);
    Q_INVOKABLE bool colorschemeLivePreview() const;
    Q_INVOKABLE void previewColorscheme(const QString &name);
    Q_INVOKABLE void clearColorschemePreview();

Q_SIGNALS:
    void paletteChanged();
    void visibilityChanged(bool visible);
    void queryInjected(const QString &text, bool submit);
    void searchResultsReady(const QVariantList &results, bool preserveSelection, bool appsStage);
    // Streaming search chunk (T9), emitted off the worker thread well
    // before the final searchResultsReady: pluginId empty = initial apps
    // chunk, otherwise one finished plugin's items.
    void searchChunkReady(const QVariantList &results, const QString &pluginId, bool preserveSelection);
    void launchFinished(const QVariantMap &result, int rowIndex);
    void actionFinished(bool ok, int rowIndex);

private:
    static bool timingLoggingEnabled();
    static QVariantList searchBlocking(const QString &text, bool appsOnly);
    struct SearchStreamCtx;
    static void searchStreamTrampoline(void *userdata, const char *line);
    static QVariantList searchStreamingBlocking(const QString &text, SearchStreamCtx *ctx);
    quint64 currentSearchGeneration() const { return m_searchGeneration.load(std::memory_order_relaxed); }
    quint64 bumpSearchGeneration() { return m_searchGeneration.fetch_add(1, std::memory_order_relaxed) + 1; }
    void runSearchStage(quint64 generation, const QString &text, bool preserveSelection, bool appsOnly,
                        bool chainFullAfterApps);
    void startSearchNow(const QString &text, bool preserveSelection);
    void startFullSearch(const QString &text, bool preserveSelection);
    void clearArmedCommand();
    void updateIdleExitTimer();
    void startDaemonStateWatch();
    void handleDaemonStateJson(const QString &json);
    // Worker-thread bodies (T6): pure functions of value copies (result,
    // confirm-state snapshot); never touch members or emit signals. The
    // returned map may carry "_hide"/"_confirm*" keys for the finished
    // handler to apply on the UI thread.
    static QVariantMap launchBlocking(const QVariantMap &result, bool secondary, int rowIndex,
                                      const QString &confirmPlugin, int confirmRowIndex,
                                      const QByteArray &confirmOriginalPayloadJson,
                                      const QByteArray &confirmPayloadJson, int targetDesktop = 0);

    bool m_daemonVisible = false;
    // Virtual-desktop prefetch from the daemon state poll (Alt+N launch).
    int m_desktopCount = 0;
    int m_currentDesktop = 0;
    bool m_shuttingDown = false;
    QString m_lastSeed;
    qint64 m_lastVersion = -1;
    qint64 m_lastStateSeq = -1;
    // Atomic: read by streaming worker threads (T9) to drop stale chunks.
    std::atomic<quint64> m_searchGeneration{0};
    QString m_confirmPlugin;
    int m_confirmRowIndex = -1;
    QByteArray m_confirmOriginalPayloadJson;
    QByteArray m_confirmPayloadJson;
    QTimer *m_searchDebounceTimer = nullptr;
    QTimer *m_idleExitTimer = nullptr;
    QFutureWatcher<QString> *m_daemonPollWatcher = nullptr;
    QFutureWatcher<bool> *m_paletteWatcher = nullptr;
    QThreadPool *m_searchPool = nullptr;
    mutable QHash<QString, QVariantMap> m_uiSlotCache;
    mutable quint64 m_uiSlotGeneration = 0;
    QString m_pendingSearchText;
    bool m_pendingSearchPreserveSelection = false;
    bool m_launchInFlight = false;
    bool m_actionInFlight = false;
    bool m_cursorHidden = false;
};

extern "C" GuiBackend *create_gui_backend();
extern "C" void install_backend(QQmlApplicationEngine *engine, GuiBackend *backend);
