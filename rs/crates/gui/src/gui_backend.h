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

class GuiBackend final : public QObject
{
    Q_OBJECT

public:
    explicit GuiBackend(QObject *parent = nullptr);
    ~GuiBackend() override;

    Q_INVOKABLE QString searchPosition() const;
    Q_INVOKABLE int maxVisibleRows() const;
    Q_INVOKABLE QVariantMap currentPalette() const;
    Q_INVOKABLE QVariantMap uiSlotForResult(const QVariantMap &result, const QString &slot) const;
    Q_INVOKABLE QVariantList search(const QString &text) const;
    Q_INVOKABLE bool timingEnabled() const;
    Q_INVOKABLE void searchAsync(const QString &text, bool preserveSelection);
    Q_INVOKABLE void cancelSearches();
    Q_INVOKABLE QVariantMap commandModeForQuery(const QString &text) const;
    Q_INVOKABLE QString keybindingAction(const QVariantMap &result, const QString &combo) const;
    Q_INVOKABLE bool activateAction(const QVariantMap &result, const QString &action) const;
    Q_INVOKABLE void notifyHidden();
    Q_INVOKABLE QVariantMap launchResult(const QVariantMap &result, bool secondary);
    Q_INVOKABLE void cycleColorscheme(int delta);

Q_SIGNALS:
    void paletteChanged();
    void visibilityChanged(bool visible);
    void queryInjected(const QString &text, bool submit);
    void searchResultsReady(const QVariantList &results, bool preserveSelection, bool appsStage);

private:
    static bool timingLoggingEnabled();
    static QVariantList searchBlocking(const QString &text, bool appsOnly);
    void runSearchStage(quint64 generation, const QString &text, bool preserveSelection, bool appsOnly,
                        bool chainFullAfterApps);
    void startSearchNow(const QString &text, bool preserveSelection);
    void startFullSearch(const QString &text, bool preserveSelection);
    void clearArmedCommand();
    void startDaemonStateWatch();
    void handleDaemonStateJson(const QString &json);
    QVariantMap launchCommandResult(const QVariantMap &result);

    bool m_daemonVisible = false;
    bool m_shuttingDown = false;
    QString m_lastSeed;
    qint64 m_lastVersion = -1;
    qint64 m_lastStateSeq = -1;
    quint64 m_searchGeneration = 0;
    QString m_armedCommandName;
    QString m_armedCommandToken;
    QTimer *m_searchDebounceTimer = nullptr;
    QFutureWatcher<QString> *m_daemonPollWatcher = nullptr;
    QFutureWatcher<bool> *m_paletteWatcher = nullptr;
    QThreadPool *m_searchPool = nullptr;
    mutable QHash<QString, QVariantMap> m_uiSlotCache;
    mutable quint64 m_uiSlotGeneration = 0;
    QString m_pendingSearchText;
    bool m_pendingSearchPreserveSelection = false;
};

extern "C" GuiBackend *create_gui_backend();
extern "C" void install_backend(QQmlApplicationEngine *engine, GuiBackend *backend);
