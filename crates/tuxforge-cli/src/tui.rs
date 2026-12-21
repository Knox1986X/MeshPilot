//! ratatui interface for servers and SSH sessions.
//!
//! Keys: ↑/↓ or j/k move, Enter shows details, `d` toggles dry-run, `a` applies the
//! selected module, `A` applies every suggested module, `r` rescans, `q` quits.

use std::io::{IsTerminal, Stdout};
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::{Frame, Terminal};

use tuxforge_core::engine::{self, ScanSummary};
use tuxforge_core::modules::ModuleStatus;
use tuxforge_core::SystemContext;

type Tui = Terminal<CrosstermBackend<Stdout>>;

struct App {
    summary: ScanSummary,
    state: ListState,
    dry_run: bool,
    status: String,
    log: Vec<String>,
    category_filter: Option<usize>,
}

impl App {
    fn new(summary: ScanSummary, dry_run: bool) -> Self {
        let mut state = ListState::default();
        state.select(Some(0));
        App {
            summary,
            state,
            dry_run,
            status: "ready".into(),
            log: Vec::new(),
            category_filter: None,
        }
    }

    /// Modules currently visible (respecting the category filter).
    fn visible(&self) -> Vec<usize> {
        self.summary
            .modules
            .iter()
            .enumerate()
            .filter(|(_, module)| match self.category_filter {
                None => true,
                Some(index) => {
                    let categories = self.categories();
                    categories
                        .get(index)
                        .map(|category| module.category == *category)
                        .unwrap_or(true)
                }
            })
            .map(|(index, _)| index)
            .collect()
    }

    fn categories(&self) -> Vec<tuxforge_core::modules::Category> {
        let mut categories = Vec::new();
        for module in &self.summary.modules {
            if !categories.contains(&module.category) {
                categories.push(module.category);
            }
        }
        categories
    }

    fn selected_module(&self) -> Option<usize> {
        let visible = self.visible();
        self.state
            .selected()
            .and_then(|index| visible.get(index).copied())
    }

    fn move_selection(&mut self, delta: isize) {
        let visible = self.visible();
        if visible.is_empty() {
            return;
        }
        let current = self.state.selected().unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, visible.len() as isize - 1);
        self.state.select(Some(next as usize));
    }

    fn note(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.status = message.clone();
        self.log.push(format!("{} {}", chrono::Local::now().format("%H:%M:%S"), message));
        if self.log.len() > 200 {
            self.log.remove(0);
        }
    }
}

/// Entry point used by `tuxforge --tui`.
pub async fn run(ctx: SystemContext) -> tuxforge_core::Result<i32> {
    let summary = engine::scan_all(&ctx, None).await?;
    let mut app = App::new(summary, ctx.dry_run);
    app.note(format!(
        "{} · {} · score {}/100",
        ctx.distro.name,
        ctx.hardware.cpu.model,
        app.summary.score.overall
    ));

    // Without a TTY (piped output) fall back to a plain listing.
    if !std::io::stdout().is_terminal() {
        for module in &app.summary.modules {
            println!(
                "{} {:>4} {}",
                module.id,
                module.score,
                module.status.id()
            );
        }
        return Ok(0);
    }

    let mut terminal = setup_terminal()?;
    let result = event_loop(&mut terminal, &mut app, &ctx).await;
    restore_terminal(&mut terminal)?;
    result
}

fn setup_terminal() -> tuxforge_core::Result<Tui> {
    enable_raw_mode()
        .map_err(|err| tuxforge_core::Error::other(format!("enable_raw_mode: {err}")))?;
    let mut stdout = std::io::stdout();
    crossterm::execute!(stdout, EnterAlternateScreen)
        .map_err(|err| tuxforge_core::Error::other(format!("alternate screen: {err}")))?;
    let backend = CrosstermBackend::new(stdout);
    Terminal::new(backend).map_err(|err| tuxforge_core::Error::other(format!("terminal: {err}")))
}

fn restore_terminal(terminal: &mut Tui) -> tuxforge_core::Result<()> {
    disable_raw_mode().ok();
    crossterm::execute!(terminal.backend_mut(), LeaveAlternateScreen).ok();
    terminal.show_cursor().ok();
    Ok(())
}

async fn event_loop(
    terminal: &mut Tui,
    app: &mut App,
    ctx: &SystemContext,
) -> tuxforge_core::Result<i32> {
    loop {
        terminal
            .draw(|frame| ui(frame, app))
            .map_err(|err| tuxforge_core::Error::other(format!("draw: {err}")))?;

        if !event::poll(Duration::from_millis(250))
            .map_err(|err| tuxforge_core::Error::other(format!("poll: {err}")))?
        {
            continue;
        }
        let Event::Key(key) = event::read()
            .map_err(|err| tuxforge_core::Error::other(format!("read: {err}")))?
        else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }

        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => return Ok(0),
            KeyCode::Up | KeyCode::Char('k') => app.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => app.move_selection(1),
            KeyCode::Char('d') => {
                app.dry_run = !app.dry_run;
                app.note(if app.dry_run {
                    "dry-run enabled — nothing will be written"
                } else {
                    "dry-run disabled — changes will be applied"
                });
            }
            KeyCode::Char('c') => {
                let categories = app.categories().len();
                app.category_filter = match app.category_filter {
                    None if categories > 0 => Some(0),
                    Some(index) if index + 1 < categories => Some(index + 1),
                    _ => None,
                };
                app.state.select(Some(0));
                let label = app
                    .category_filter
                    .and_then(|index| app.categories().get(index).map(|c| c.id().to_string()))
                    .unwrap_or_else(|| "all".into());
                app.note(format!("filter: {label}"));
            }
            KeyCode::Char('r') => {
                app.note("rescanning…");
                match engine::scan_all(ctx, None).await {
                    Ok(summary) => {
                        app.summary = summary;
                        app.note(format!("score {}/100", app.summary.score.overall));
                    }
                    Err(err) => app.note(format!("scan failed: {err}")),
                }
            }
            KeyCode::Char('a') | KeyCode::Enter => {
                let Some(index) = app.selected_module() else {
                    continue;
                };
                let id = app.summary.modules[index].id.clone();
                app.note(format!("applying {id} (dry-run: {})", app.dry_run));
                match engine::apply_modules(ctx, std::slice::from_ref(&id), app.dry_run).await {
                    Ok(summary) => {
                        let module = summary.modules.first();
                        let changes = module
                            .map(|module| module.result.changes.len())
                            .unwrap_or_default();
                        let error = module.and_then(|module| module.error.clone());
                        app.note(match error {
                            Some(error) => format!("{id}: {error}"),
                            None => format!("{id}: {changes} change(s)"),
                        });
                    }
                    Err(err) => app.note(format!("{id}: {err}")),
                }
            }
            KeyCode::Char('A') => {
                let ids: Vec<String> = app
                    .summary
                    .modules
                    .iter()
                    .filter(|module| module.can_apply && module.has_findings())
                    .map(|module| module.id.clone())
                    .collect();
                app.note(format!("applying {} modules…", ids.len()));
                match engine::apply_modules(ctx, &ids, app.dry_run).await {
                    Ok(summary) => app.note(format!(
                        "{} applied, {} skipped, {} failed",
                        summary.applied, summary.skipped, summary.failed
                    )),
                    Err(err) => app.note(format!("apply failed: {err}")),
                }
            }
            _ => {}
        }
    }
}

fn ui(frame: &mut Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Min(8),
            Constraint::Length(8),
            Constraint::Length(1),
        ])
        .split(frame.area());

    header(frame, chunks[0], app);
    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
        .split(chunks[1]);
    module_list(frame, body[0], app);
    details(frame, body[1], app);
    log_pane(frame, chunks[2], app);
    footer(frame, chunks[3], app);
}

fn header(frame: &mut Frame, area: Rect, app: &App) {
    let score = app.summary.score.overall;
    let color = match score {
        85..=100 => Color::Green,
        65..=84 => Color::Cyan,
        45..=64 => Color::Yellow,
        _ => Color::Red,
    };
    let filled = (score as usize * 30) / 100;
    let gauge = format!("{}{}", "█".repeat(filled), "░".repeat(30 - filled));
    let title = Line::from(vec![
        Span::styled(" TuxForge ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
        Span::raw(format!("v{}  ", tuxforge_core::VERSION)),
        Span::styled(gauge, Style::default().fg(color)),
        Span::styled(format!(" {score}/100 "), Style::default().fg(color).add_modifier(Modifier::BOLD)),
        Span::styled(format!("grade {}  ", app.summary.score.grade), Style::default().fg(color)),
        Span::raw(format!(
            "{} · {} · dry-run: {}",
            app.summary.distro.name,
            app.summary.hardware.cpu_model,
            if app.dry_run { "ON" } else { "off" }
        )),
    ]);
    let block = Block::default().borders(Borders::ALL).title(" system ");
    let paragraph = Paragraph::new(vec![
        title,
        Line::from(Span::styled(
            format!(
                " {} problems · {} modules · scanned in {} ms",
                app.summary.problems().len(),
                app.summary.modules.len(),
                app.summary.duration_ms
            ),
            Style::default().fg(Color::DarkGray),
        )),
    ])
    .block(block);
    frame.render_widget(paragraph, area);
}

fn module_list(frame: &mut Frame, area: Rect, app: &mut App) {
    let visible = app.visible();
    let items: Vec<ListItem> = visible
        .iter()
        .map(|index| {
            let module = &app.summary.modules[*index];
            let (symbol, color) = match module.status {
                ModuleStatus::Optimal => ("✅", Color::Green),
                ModuleStatus::CanImprove => ("⚠️ ", Color::Yellow),
                ModuleStatus::Problem => ("❌", Color::Red),
                ModuleStatus::Unsupported => ("·", Color::DarkGray),
            };
            ListItem::new(Line::from(vec![
                Span::raw(format!(" {symbol} ")),
                Span::styled(
                    format!("{:<22}", truncate(&module.name, 22)),
                    Style::default().fg(Color::White),
                ),
                Span::styled(
                    format!("{:>3} ", module.score),
                    Style::default().fg(color),
                ),
                Span::styled(
                    format!("{}", truncate(module.category.id(), 13)),
                    Style::default().fg(Color::DarkGray),
                ),
            ]))
        })
        .collect();

    let title = match app.category_filter {
        Some(index) => format!(
            " modules — {} ",
            app.categories()
                .get(index)
                .map(|category| category.id())
                .unwrap_or("all")
        ),
        None => " modules (c: filter) ".into(),
    };
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(
            Style::default()
                .bg(Color::Rgb(20, 60, 75))
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");
    frame.render_stateful_widget(list, area, &mut app.state);
}

fn details(frame: &mut Frame, area: Rect, app: &App) {
    let mut lines: Vec<Line> = Vec::new();
    if let Some(index) = app.selected_module() {
        let module = &app.summary.modules[index];
        lines.push(Line::from(Span::styled(
            module.name.clone(),
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        )));
        lines.push(Line::from(Span::styled(
            module.description.clone(),
            Style::default().fg(Color::Gray),
        )));
        lines.push(Line::from(""));
        lines.push(Line::from(format!(
            "score {} · risk {} · {}",
            module.score,
            module.risk.id(),
            if module.can_apply { "can apply" } else { "read-only" }
        )));
        if let Some(error) = &module.error {
            lines.push(Line::from(Span::styled(
                format!("error: {error}"),
                Style::default().fg(Color::Red),
            )));
        }
        if !module.findings.is_empty() {
            lines.push(Line::from(Span::styled(
                "findings",
                Style::default().add_modifier(Modifier::BOLD),
            )));
            for finding in module.findings.iter().take(6) {
                lines.push(Line::from(vec![
                    Span::styled(
                        format!(" {} ", finding.severity.id()),
                        Style::default().fg(match finding.severity {
                            tuxforge_core::modules::Severity::Critical => Color::Red,
                            tuxforge_core::modules::Severity::Warning => Color::Yellow,
                            tuxforge_core::modules::Severity::Info => Color::DarkGray,
                        }),
                    ),
                    Span::raw(finding.title.clone()),
                ]));
            }
        }
        if !module.details.is_empty() {
            lines.push(Line::from(Span::styled(
                "details",
                Style::default().add_modifier(Modifier::BOLD),
            )));
            for (key, value) in module.details.iter().take(8) {
                lines.push(Line::from(vec![
                    Span::styled(format!(" {key}: "), Style::default().fg(Color::DarkGray)),
                    Span::raw(truncate(value, 48)),
                ]));
            }
        }
    } else {
        lines.push(Line::from("no module selected"));
    }

    frame.render_widget(
        Paragraph::new(lines)
            .block(Block::default().borders(Borders::ALL).title(" details "))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn log_pane(frame: &mut Frame, area: Rect, app: &App) {
    let lines: Vec<Line> = app
        .log
        .iter()
        .rev()
        .take(area.height.saturating_sub(2) as usize)
        .rev()
        .map(|entry| Line::from(Span::styled(entry.clone(), Style::default().fg(Color::Gray))))
        .collect();
    frame.render_widget(
        Paragraph::new(lines).block(Block::default().borders(Borders::ALL).title(" log ")),
        area,
    );
}

fn footer(frame: &mut Frame, area: Rect, app: &App) {
    let text = format!(
        " q quit · ↑↓/jk move · a apply · A apply all · d dry-run ({}) · r rescan · c filter   |   {}",
        if app.dry_run { "on" } else { "off" },
        truncate(&app.status, 60)
    );
    frame.render_widget(
        Paragraph::new(Span::styled(text, Style::default().fg(Color::DarkGray))),
        area,
    );
}

fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(width.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncation_is_safe_for_unicode() {
        assert_eq!(truncate("abc", 10), "abc");
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("тест", 3), "те…");
    }
}
