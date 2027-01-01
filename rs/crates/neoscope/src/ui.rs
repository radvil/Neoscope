use std::io::{IsTerminal, Write as _};
use std::time::Duration;

use comfy_table::modifiers::UTF8_ROUND_CORNERS;
use comfy_table::presets::UTF8_FULL;
use comfy_table::{Attribute, Cell, ContentArrangement, Table};
use console::{measure_text_width, style, truncate_str, Term};
use indicatif::{ProgressBar, ProgressStyle};

#[derive(Debug, Clone)]
pub enum CliError {
    Usage(String),
    Operational(String),
}

impl CliError {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Usage(_) => 2,
            Self::Operational(_) => 1,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Usage(m) | Self::Operational(m) => m,
        }
    }
}

impl From<String> for CliError {
    fn from(value: String) -> Self {
        Self::Operational(value)
    }
}

pub fn stdout_styled() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

pub fn stderr_styled() -> bool {
    std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

pub fn term_width() -> usize {
    let (_, cols) = Term::stdout().size();
    if cols >= 40 {
        cols as usize
    } else {
        80
    }
}

pub fn truncate(text: &str, max_width: usize) -> String {
    truncate_str(text, max_width.max(8), "…").into_owned()
}

pub fn dim(text: &str, styled: bool) -> String {
    if styled {
        style(text).dim().to_string()
    } else {
        text.to_string()
    }
}

pub fn bold(text: &str, styled: bool) -> String {
    if styled {
        style(text).bold().to_string()
    } else {
        text.to_string()
    }
}

pub fn cyan(text: &str, styled: bool) -> String {
    if styled {
        style(text).cyan().bold().to_string()
    } else {
        text.to_string()
    }
}

pub fn green(text: &str, styled: bool) -> String {
    if styled {
        style(text).green().bold().to_string()
    } else {
        text.to_string()
    }
}

pub fn yellow(text: &str, styled: bool) -> String {
    if styled {
        style(text).yellow().bold().to_string()
    } else {
        text.to_string()
    }
}

pub fn red(text: &str, styled: bool) -> String {
    if styled {
        style(text).red().bold().to_string()
    } else {
        text.to_string()
    }
}

pub fn badge_info(styled: bool) -> String {
    cyan("INFO", styled)
}

pub fn badge_success(styled: bool) -> String {
    green("SUCCESS", styled)
}

pub fn badge_warn(styled: bool) -> String {
    yellow("WARN", styled)
}

pub fn badge_error(styled: bool) -> String {
    red("ERROR", styled)
}

pub fn print_info(msg: &str) {
    let styled = stderr_styled();
    eprintln!("  {}: {msg}", badge_info(styled));
}

pub fn print_success(msg: &str) {
    let styled = stderr_styled();
    eprintln!("  {}: {msg}", badge_success(styled));
}

pub fn print_warn(msg: &str) {
    let styled = stderr_styled();
    eprintln!("  {}: {msg}", badge_warn(styled));
}

pub fn write_stdout_line(line: &str) {
    let mut out = std::io::stdout().lock();
    if let Err(e) = writeln!(out, "{line}").and_then(|()| out.flush()) {
        if e.kind() != std::io::ErrorKind::BrokenPipe {
            eprintln!("error: failed to write stdout: {e}");
        }
    }
}

pub fn confirm_prompt(message: &str, yes: bool) -> Result<bool, CliError> {
    if yes {
        return Ok(true);
    }
    if !std::io::stdin().is_terminal() {
        return Err(CliError::Usage(format!(
            "{message} requires interactive confirmation; pass --yes to confirm non-interactively"
        )));
    }
    eprint!("  {message} [y/N]: ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|e| CliError::Operational(format!("failed to read confirmation: {e}")))?;
    let answer = line.trim();
    Ok(answer == "y" || answer == "Y" || answer == "yes" || answer == "YES")
}

fn strip_ansi(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'[' {
            i += 2;
            while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
        } else {
            let ch = input[i..].chars().next().expect("valid utf-8 boundary");
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

pub struct CliTable {
    inner: Table,
}

impl CliTable {
    pub fn add_row<I, T>(&mut self, cells: I)
    where
        I: IntoIterator<Item = T>,
        T: Into<String>,
    {
        let cells: Vec<Cell> = cells
            .into_iter()
            .map(|c| Cell::new(strip_ansi(&c.into())))
            .collect();
        self.inner.add_row(cells);
    }

    pub fn add_row_cells<I>(&mut self, cells: I)
    where
        I: IntoIterator<Item = Cell>,
    {
        self.inner.add_row(cells.into_iter().collect::<Vec<_>>());
    }
}

impl std::fmt::Display for CliTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.inner)
    }
}

pub struct ColumnList {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl ColumnList {
    pub fn add_row<I, T>(&mut self, cells: I)
    where
        I: IntoIterator<Item = T>,
        T: Into<String>,
    {
        self.rows.push(cells.into_iter().map(Into::into).collect());
    }
}

impl std::fmt::Display for ColumnList {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let cols = self.headers.len();
        let mut widths: Vec<usize> = self.headers.iter().map(|h| measure_text_width(h)).collect();
        for row in &self.rows {
            for (i, cell) in row.iter().enumerate().take(cols) {
                widths[i] = widths[i].max(measure_text_width(cell));
            }
        }
        let styled = stdout_styled();
        let write_row = |f: &mut std::fmt::Formatter<'_>, cells: &[String]| -> std::fmt::Result {
            write!(f, "  ")?;
            for (i, cell) in cells.iter().enumerate() {
                if i + 1 == cols {
                    write!(f, "{cell}")?;
                } else {
                    let pad = widths[i].saturating_sub(measure_text_width(cell));
                    write!(f, "{cell}{}", " ".repeat(pad + 2))?;
                }
            }
            writeln!(f)
        };
        write_row(
            f,
            &self
                .headers
                .iter()
                .map(|h| bold(h, styled))
                .collect::<Vec<_>>(),
        )?;
        for row in &self.rows {
            write_row(f, row)?;
        }
        Ok(())
    }
}

pub fn new_list(headers: &[&str]) -> ColumnList {
    ColumnList {
        headers: headers.iter().map(|h| (*h).to_string()).collect(),
        rows: Vec::new(),
    }
}

pub fn new_table(headers: &[&str]) -> CliTable {
    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::DynamicFullWidth)
        .set_width(term_width().saturating_sub(1).clamp(20, u16::MAX as usize) as u16);
    table.set_header(
        headers
            .iter()
            .map(|h| Cell::new(*h).add_attribute(Attribute::Bold))
            .collect::<Vec<_>>(),
    );
    CliTable { inner: table }
}

pub struct Loader {
    pb: Option<ProgressBar>,
    msg: String,
    enabled: bool,
}

impl Loader {
    pub fn start(message: &str, enabled: bool) -> Self {
        if !enabled {
            return Self {
                pb: None,
                msg: message.to_string(),
                enabled: false,
            };
        }
        if std::io::stderr().is_terminal() {
            let pb = ProgressBar::new_spinner();
            pb.set_style(
                ProgressStyle::with_template("  {spinner:.cyan} {msg}")
                    .unwrap_or_else(|_| ProgressStyle::default_spinner()),
            );
            pb.set_message(message.to_string());
            pb.enable_steady_tick(Duration::from_millis(80));
            Self {
                pb: Some(pb),
                msg: message.to_string(),
                enabled: true,
            }
        } else {
            eprintln!("  - {message}");
            Self {
                pb: None,
                msg: message.to_string(),
                enabled: true,
            }
        }
    }

    pub fn finish_ok(&mut self, done_msg: Option<&str>) {
        if !self.enabled {
            return;
        }
        let text = done_msg.unwrap_or(&self.msg);
        let styled = stderr_styled();
        if let Some(pb) = self.pb.take() {
            pb.finish_and_clear();
        }
        eprintln!("  {} {text}", green("✓", styled));
    }

    pub fn finish_err(&mut self, err_msg: Option<&str>) {
        if !self.enabled {
            return;
        }
        let text = err_msg.unwrap_or(&self.msg);
        let styled = stderr_styled();
        if let Some(pb) = self.pb.take() {
            pb.finish_and_clear();
        }
        eprintln!("  {} {text}", red("ERROR", styled));
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        if let Some(pb) = self.pb.take() {
            pb.finish_and_clear();
        }
    }
}

pub struct Stepper {
    total: usize,
    current: usize,
    enabled: bool,
}

impl Stepper {
    pub fn new(total: usize, enabled: bool) -> Self {
        Self {
            total,
            current: 0,
            enabled,
        }
    }

    pub fn next_step(&mut self, label: &str) -> Loader {
        self.current += 1;
        let styled = stderr_styled();
        let prefix = dim(&format!("[{}/{}]", self.current, self.total), styled);
        Loader::start(&format!("{prefix} {label}"), self.enabled)
    }
}

fn help_section(title: &str, styled: bool) {
    write_stdout_line("");
    write_stdout_line(&format!("  {}", bold(title, styled)));
}

fn help_row(cmd: &str, desc: &str, styled: bool) {
    let max_desc = term_width().saturating_sub(38).max(24);
    let desc_tr = truncate(desc, max_desc);
    write_stdout_line(&format!(
        "    {:<32} {}",
        format!("{cmd:<32}"),
        dim(&desc_tr, styled)
    ));
}

fn help_group_row(cmd: &str, desc: &str, styled: bool) {
    let max_desc = term_width().saturating_sub(38).max(24);
    let desc_tr = truncate(desc, max_desc);
    write_stdout_line(&format!(
        "    {:<32} {}",
        cyan(&format!("{cmd:<32}"), styled),
        dim(&desc_tr, styled)
    ));
}

pub fn print_help() {
    let styled = stdout_styled();
    write_stdout_line("");
    write_stdout_line(&format!(
        "  {} {}",
        cyan(neoscope_core::PROGRAM_NAME, styled),
        dim("— keyboard-driven launcher & command palette", styled)
    ));

    help_section("Usage", styled);
    write_stdout_line(&format!(
        "    {} {}",
        bold("neoscope", styled),
        dim("[--json] <command> [args]", styled)
    ));
    write_stdout_line(&format!(
        "    {} {}",
        bold("neoscope", styled),
        dim("<group> --help", styled)
    ));

    help_section("Commands", styled);
    help_group_row(
        "daemon <subcommand>",
        "Manage daemon (start, status, reload, clear-cache, search, run, launch-exec)",
        styled,
    );
    help_group_row(
        "gui <subcommand>",
        "Control GUI & appearance (open, toggle, hide, colorschemes, suicide-on-idle)",
        styled,
    );
    help_group_row(
        "plugin <subcommand>",
        "Manage plugins (list, install)",
        styled,
    );
    help_row(
        "force-reload",
        "Reload daemon + restart GUI process (recovers a wedged GUI)",
        styled,
    );
    help_row(
        "logs",
        "Show GUI/daemon logs and runtime state for debugging",
        styled,
    );
    help_row(
        "upgrade",
        "Check latest release, verify SHA-256, install prebuilt bundle",
        styled,
    );
    help_row(
        "self-uninstall",
        "Remove installer-managed install (default: keep config/plugins)",
        styled,
    );
    help_row(
        "checkhealth",
        "Diagnose config, plugins, prefixes, icons, and executables",
        styled,
    );

    help_section("Debug / manual", styled);
    help_row("--list-apps", "List launchable desktop apps", styled);
    help_row(
        "--search-apps <query> [limit]",
        "Search desktop apps",
        styled,
    );
    help_row(
        "--launch-argv <file.desktop>",
        "Show launch argv for desktop entry",
        styled,
    );
    help_row("--launch <file.desktop>", "Launch desktop entry", styled);
    help_row(
        "--search-plugin <id> <query>",
        "Run a plugin search manually",
        styled,
    );

    help_section("Options", styled);
    help_row("--json", "Emit machine-readable JSON output", styled);
    help_row(
        "--yes",
        "Auto-confirm prompts (e.g. clear-cache, run, upgrade)",
        styled,
    );
    help_row(
        "--remove-config",
        "self-uninstall: remove ~/.config/neoscope/config.json",
        styled,
    );
    help_row(
        "--remove-plugins",
        "self-uninstall: remove ~/.config/neoscope/plugins/",
        styled,
    );
    help_row(
        "--remove-cache",
        "self-uninstall: remove ~/.cache/neoscope/",
        styled,
    );
    help_row("--force", "upgrade: force-stop a running daemon", styled);
    help_row("--check", "upgrade: report daemon status only", styled);
    help_row("--restart", "upgrade: restart daemon after upgrade", styled);
    help_row("-V, --version", "Show version", styled);
    help_row("-h, --help", "Show this help", styled);
    write_stdout_line("");
}

pub fn print_daemon_help() {
    let styled = stdout_styled();
    write_stdout_line("");
    write_stdout_line(&format!(
        "  {} {}",
        cyan("neoscope daemon", styled),
        dim("— daemon lifecycle, IPC & plugin execution", styled)
    ));
    help_section("Usage", styled);
    write_stdout_line(&format!(
        "    {} {}",
        bold("neoscope daemon", styled),
        dim("<subcommand> [args]", styled)
    ));
    help_section("Subcommands", styled);
    help_row("start", "Run the daemon (foreground)", styled);
    help_row("status", "Check daemon status", styled);
    help_row("reload", "Reload daemon config and plugins", styled);
    help_row(
        "clear-cache [--yes]",
        "Clear plugin caches (prompts unless --yes)",
        styled,
    );
    help_row("search <query>", "Search via daemon", styled);
    help_row(
        "run <plugin> <id> [--yes]",
        "Run a plugin action by id (prompts if dangerous)",
        styled,
    );
    help_row("launch-exec <exec>", "Launch desktop exec string", styled);
    write_stdout_line("");
}

pub fn print_gui_help() {
    let styled = stdout_styled();
    write_stdout_line("");
    write_stdout_line(&format!(
        "  {} {}",
        cyan("neoscope gui", styled),
        dim("— overlay visibility, input buffer & appearance", styled)
    ));
    help_section("Usage", styled);
    write_stdout_line(&format!(
        "    {} {}",
        bold("neoscope gui", styled),
        dim("<subcommand> [args]", styled)
    ));
    help_section("Subcommands", styled);
    help_row("open [text]", "Open launcher (optional seed text)", styled);
    help_row(
        "toggle [text]",
        "Toggle launcher (optional seed text)",
        styled,
    );
    help_row("hide", "Hide launcher", styled);
    help_row("flush", "Flush pending input buffer", styled);
    help_row("buffer-key <key>", "Send one buffered key", styled);
    help_row("list-colorschemes", "List available colorschemes", styled);
    help_row(
        "set-colorscheme <name|auto>",
        "Set active colorscheme (or 'auto' to follow system)",
        styled,
    );
    help_row("cycle-colorscheme [delta]", "Cycle colorscheme", styled);
    help_row(
        "suicide-on-idle on|off",
        "Exit hidden GUI after respawn timeout",
        styled,
    );
    write_stdout_line("");
}

pub fn print_plugin_help() {
    let styled = stdout_styled();
    write_stdout_line("");
    write_stdout_line(&format!(
        "  {} {}",
        cyan("neoscope plugin", styled),
        dim("— inspect & install plugins", styled)
    ));
    help_section("Usage", styled);
    write_stdout_line(&format!(
        "    {} {}",
        bold("neoscope plugin", styled),
        dim("<subcommand> [args]", styled)
    ));
    help_section("Subcommands", styled);
    help_row("list", "List discovered plugins and theme packs", styled);
    help_row(
        "show <plugin-name>",
        "Show plugin metadata and default/current options",
        styled,
    );
    help_row(
        "install <url-or-path>",
        "Install plugin into ~/.config/neoscope/plugins/<id>/",
        styled,
    );
    write_stdout_line("");
}
