# Neoscope Audit: facts about the current app

> **For:** AI agents and the owner. Read with `Roadmap.md` in the same folder, `docs/rewrite/`. Source paths are relative to `src/` unless they start with `docs/`.
> **Checked against:** this repository, `/media/data/Projects/Personal/Tools/Neoscope` — split from `radvil/dotfiles`, folder `neoscope/`, with fresh history (split commit `241ba4e3052d0f73edea38729226ce252e29a31e`).
> **Trust order:** for how the app behaves now, the code wins over this file. For what to build, `Roadmap.md` wins. If they disagree, report it; do not guess.
>
> **Goal:** replace all Python with Rust. The QML screen stays.
## 1. The idea in one picture

```text
Shortcut key ──> neoscope toggle ──> daemon ──> screen (QML)
                 (short command)     (always     (what you see)
                                      running)
                                        │
                                        ├── finds apps
                                        ├── asks plugins for results
                                        └── reads config and colors
```

You are rewriting the **daemon** and the **command**. You are not redrawing the screen.

## 2. Words you will meet

| Word | Meaning |
| --- | --- |
| Daemon | A program that stays running in the background |
| CLI | A command you type, such as `neoscope toggle` |
| IPC / socket | The private "pipe" the command uses to talk to the daemon |
| QML | Qt's language for describing screens |
| Bridge | The library that lets QML call Rust code |
| Crate | A Rust package or library |
| Plugin | An extra source of results, such as the calculator |
| `.desktop` file | A Linux file that describes an installed app |
| `kdeglobals` | The KDE file that holds your current colors |

## 3. What you have

| Part | Where (inside `src/`) | What happens to it | Difficulty |
| --- | --- | --- | --- |
| Command | `neoscope`, `backend/cli.py` | Rewrite | Easy |
| Paths and config | `backend/paths.py`, `config.py` | Rewrite | Easy |
| Colors | `backend/themes.py`, `palette.py`, `colorschemes/` | Rewrite code, keep JSON | Easy |
| App list | `backend/apps.py` | Rewrite | Medium |
| Command-to-daemon talk | `backend/ipc.py`, part of `daemon.py` | Rewrite | Medium |
| Plugin loading | `backend/plugins.py`, `api.py`, `runtime.py` | Replace with a plugin host that runs separate programs | **Hard** |
| Screen connection | rest of `daemon.py` | Rewrite | **Hard** |
| Screen | `ui/*.qml`, plugin `*.qml` | Keep, with small edits if needed | None or small |
| Plugins | `plugins/*/plugin.py` | Rewrite each as its own program, all of them | Easy to hard |
| Theme plugins | `../plugins/theme-*` | Keep as folders, with `plugin.json` only | Easy |

## 4. What must keep working

**Commands:** `daemon`, `open [text]`, `toggle [text]`, `hide`, `reload`, `clear-cache`, `flush`, `buffer-key <key>`, `list-colorschemes`, `set-colorscheme <name>`, `follow-system on|off`, `plugins`, `commands`, `command <name>`.

**Keys:** `Up`/`Down` or `Ctrl+P`/`Ctrl+N` move. `Enter` runs. `Alt+Enter` does the second action. `Esc` or `Ctrl+[` closes. `Ctrl+H`/`Ctrl+L` change colors. `Ctrl+D` is used by some plugins.

**Settings in `config.json`:** `followSystem`, `activeColorscheme`, `bufferTimeoutMs`, `maxResults`, `maxVisibleRows`, `searchPosition` (`top`, `center`, `bottom`), `plugins`.

**Plugins:**

| Plugin | You type | Needs |
| --- | --- | --- |
| calculator | `2+2`, `=42`, `calc 3*3` | clipboard tool |
| converter | `72f`, `100 km to miles`, `1 USD to IDR` | internet for currency |
| color | `#ff0033`, `rgb(255,0,51)` | its own QML files |
| emoji | `emoji fire`, `:fire` | clipboard tool |
| google | any text (see its plugin files) | browser |
| youtube | `yt cats`, `youtube cats` | browser |
| clipboard | `clip word`, `cp word` | `cliphist` |
| window | `/w`, `/win`, `/window` | KWin, `busctl` |
| audio | `/sink`, `/audio` | `pactl` or `wpctl` |
| tmux | `/tmux`, `/mx` | `tmux` |
| theme | `/theme` | nothing |
| commandline | `/cmd` | system tools, `kapture` |
| qmlslot-demo | off by default | demo, must also work |

## 5. Problems to fix, not copy

"Evidence" says how sure we are. Every `BUG` needs a manual check (no unit tests in this project — developer decision, 2026-12-27).

| ID | Problem | Evidence | Required in Rust | Fix in |
| --- | --- | --- | --- | --- |
| BUG-01 | `bufferTimeoutMs` never fires | Reproduced | Unflushed text is flushed after the timeout | P5 |
| BUG-02 | A silent connection blocks IPC | Reproduced | Read timeout on every connection | P5 |
| BUG-03 | `round(5,-(10**9))` freezes the calculator | Reproduced | Limit every input, including function arguments | P4 |
| BUG-04 | Plugin defaults get saved into `config.json` | Code reading | Keep user settings and defaults separate | P2 |
| BUG-05 | A user `.desktop` file with `NoDisplay=true` does not hide the system one | Code reading | User file overrides system file | P3 |
| BUG-06 | Apps are matched by name | Code reading | Match by desktop file ID | P3 |
| BUG-07 | `Hidden` and `Terminal` are ignored | Code reading | Handle both | P3 |
| BUG-08 | `/usr/share` beats `/usr/local/share` | Code reading | First folder in `XDG_DATA_DIRS` wins | P3 |
| BUG-09 | Plugins run on the screen's thread | Code reading | Search in the background, drop old answers | P6, P7 |
| BUG-10 | `kdeglobals` color numbers are not range-checked | Code reading | Accept 0 to 255 only | P2 |
| BUG-11 | Theme files contain `/home/radvil` wallpaper paths | Code reading | Path is a setting that allows `~` | P8 |

Not proven, so do not "fix" without asking: the 100 ms auto-hide on focus loss may close the window too eagerly, and a missing icon can be blank if both fallback icons are missing. The README says `win <words>`, but the code uses `/w`: follow the code.

Open question for the owner: "Dark Mode" passes `--theme=light` to `kapture`, and "Light Mode" passes `--theme=dark`. Keep it as is unless the owner says otherwise.

## 6. Already fixed in your current code

The previous version of this audit described an older prototype (`omarchy-search`, `launcher.py`). These items no longer apply:

- Shell injection in `launch()`: apps now start without a shell.
- Missing `notifyHidden()`: it exists.
- Unsafe config writing: it now writes a temporary file and renames it.
- Silent config errors: they are now logged.
- `Left`/`Right` for colors: the keys are `Ctrl+H`/`Ctrl+L`.
- Missing icons: a generic fallback icon is used.

## 7. Real examples your Rust version should match

These are outputs from the current Python code. They become your tests.

| You type | First result |
| --- | --- |
| `2+2` | `= 4` |
| `2^10` | `= 1024` |
| `10%3` | `= 1` |
| `=42` | `= 42` |
| `42` | nothing |
| `1/0` | nothing |
| `log(100)` | `= 4.605170186` |
| `100 km to miles` | `100 km = 62.13711922 mi` |
| `72f` | `72 °F = 22.22222222 °C` |
| `100 c to f` | `100 °C = 212 °F` |
| `1.000,50 m to km` | `1000.5 m = 1.0005 km` |
| `1 MB to Mb` | `1 mb = 8 Mb` |
| `5 kg` | `5 kg = 11.02311311 lb` |
| `#ff003380` | `#FF003380` |
| `rgb(255,0,51)` | `#FF0033` |

## 8. Contracts to keep

Read the named file before building each one.

### Settings (`backend/config.py`)

| Key | Default |
| --- | --- |
| `followSystem` | `true` |
| `activeColorscheme` | `"tokyonight"` |
| `bufferTimeoutMs` | `2000` |
| `maxResults` | `12` (limits app results) |
| `maxVisibleRows` | `6` (limit 1 to 20) |
| `searchPosition` | `"center"` |
| `plugins` | `{}` |

Bad values fall back to defaults and are logged. Palette keys: `name`, `bg`, `surface`, `fg`, `muted`, `accent`, `border` (`backend/paths.py`, `palette.py`).

### IPC (`backend/daemon.py`, `ipc.py`)

One JSON object per line over `$XDG_RUNTIME_DIR/neoscope.sock`. Replies contain `ok`, and `error` on failure. Client timeout is 1.5 s.

`cmd` values: `open` (`seed`), `toggle` (`seed`), `hide`, `buffer_key` (`key`), `flush`, `reload_config`, `clear_cache`, `commands`, `command` (`name`, `args`), `arm_command` (`name`).

### Results (`backend/plugins.py`)

Fields: `kind` (`app` or `plugin`), `plugin`, `provider`, `title`, `subtitle`, `icon`, `searchBarIcon`, `payload`, `badges`, `badge`, `ui`. Invalid `ui` values are dropped. Apps come first, then `always` plugins, then `no_results` plugins (only `google`, shown when nothing else matched).

### Screen (`ui/Main.qml`, `components/ResultRow.qml`, `docs/qml-slot-adr.md`)

Method and signal names are listed in Roadmap phase P6. Plugin QML slots are `searchbar`, `detail` and `row`; `color`, `google` and the demo use them.

### Safety behaviour (`plugins/commandline/plugin.py`)

Reboot, power off and lock need two presses of `Enter`. The confirmation lasts 10 s. For commands owned by other plugins, the daemon also requires a one-time token (15 s), so the CLI cannot skip confirmation.

### Data that can be destroyed

- `clear-cache` runs `cliphist wipe`, which erases **all** clipboard history.
- `Ctrl+D` deletes a clipboard entry or kills a detached tmux session.
- `commandline` can reboot, power off, lock, and apply `kapture` presets.

### What plugins use from the core today

The new protocol (Roadmap section 5) must cover all of these: register search, commands, actions, key bindings, layout hints, QML slots and themes; receive settings and the command list; list and apply themes; follow system colors; hide the window; run or arm another plugin's command; clear all caches.
