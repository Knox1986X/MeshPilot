//! Terminal rendering helpers (no external UI dependency).

use std::io::IsTerminal;

use tuxforge_core::engine::ModuleScan;
use tuxforge_core::modules::Severity;
use tuxforge_core::scoring::SystemScore;

fn colors_enabled() -> bool {
    if std::env::var_os("NO_COLOR").is_some() {
        return false;
    }
    std::io::stdout().is_terminal()
}

pub fn paint(text: &str, code: &str) -> String {
    if colors_enabled() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

pub fn bold(text: &str) -> String {
    paint(text, "1")
}

pub fn dim(text: &str) -> String {
    paint(text, "2")
}

pub fn cyan(text: &str) -> String {
    paint(text, "36")
}

pub fn green(text: &str) -> String {
    paint(text, "32")
}

pub fn yellow(text: &str) -> String {
    paint(text, "33")
}

pub fn red(text: &str) -> String {
    paint(text, "31")
}

pub fn severity_color(severity: Severity) -> String {
    match severity {
        Severity::Info => dim("INFO"),
        Severity::Warning => yellow("WARN"),
        Severity::Critical => red("CRIT"),
    }
}

/// Unicode bar `████░░░░`.
pub fn bar(score: u8, width: usize) -> String {
    let filled = ((score as usize * width) + 50) / 100;
    let filled = filled.min(width);
    let mut out = String::new();
    out.push_str(&"█".repeat(filled));
    out.push_str(&"░".repeat(width - filled));
    out
}

pub fn score_color(score: u8) -> String {
    let text = format!("{score:>3}/100");
    match score {
        85..=100 => green(&text),
        65..=84 => cyan(&text),
        45..=64 => yellow(&text),
        _ => red(&text),
    }
}

pub fn header(title: &str) {
    println!("\n{}", bold(&cyan(title)));
    println!("{}", dim(&"─".repeat(title.chars().count().max(10).min(60))));
}

pub fn print_score(score: &SystemScore) {
    header("System score");
    println!("  {}  {}  grade {}", score_color(score.overall), bar(score.overall, 20), score.grade);
    for category in &score.categories {
        println!(
            "  {:<16} {} {}",
            category.label,
            bar(category.score, 10),
            score_color(category.score)
        );
    }
    if score.modules > 0 {
        println!("  {}", dim(&format!("{} modules scored", score.modules)));
    }
}

pub fn print_findings(modules: &[&ModuleScan], limit: usize) {
    let mut printed = 0usize;
    for module in modules {
        for finding in &module.findings {
            if printed >= limit {
                println!("  {} … more findings hidden (use --format json)", dim("..."));
                return;
            }
            println!(
                "  {} {:<44} {}",
                severity_color(finding.severity),
                truncate(&finding.title, 44),
                dim(&format!("[{}]", module.id))
            );
            println!("        {}", finding.description);
            if finding.current_value != finding.recommended_value {
                println!(
                    "        {} → {}",
                    dim(&finding.current_value),
                    cyan(&finding.recommended_value)
                );
            }
            if let Some(explain) = &finding.explain {
                println!("        {}", dim(explain));
            }
            printed += 1;
        }
    }
    if printed == 0 {
        println!("  {}", green("No findings — nothing to fix."));
    }
}

pub fn status_label(module: &ModuleScan) -> String {
    if let Some(error) = &module.error {
        return red(&format!("error: {error}"));
    }
    match module.status {
        tuxforge_core::modules::ModuleStatus::Optimal => green("optimal"),
        tuxforge_core::modules::ModuleStatus::CanImprove => yellow("can improve"),
        tuxforge_core::modules::ModuleStatus::Problem => red("problem"),
        tuxforge_core::modules::ModuleStatus::Unsupported => dim("unsupported"),
    }
}

pub fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    let mut out: String = text.chars().take(width.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub fn kilobyte_label(bytes: u64) -> String {
    tuxforge_core::util::human_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_are_exact_width() {
        for score in [0u8, 1, 50, 99, 100] {
            assert_eq!(bar(score, 10).chars().count(), 10, "score {score}");
        }
        assert_eq!(bar(100, 4), "████");
        assert_eq!(bar(0, 4), "░░░░");
    }

    #[test]
    fn truncation_adds_an_ellipsis() {
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(truncate("a fairly long title", 8).chars().count(), 8);
        assert!(truncate("a fairly long title", 8).ends_with('…'));
    }

    #[test]
    fn colors_can_be_disabled() {
        std::env::set_var("NO_COLOR", "1");
        assert_eq!(paint("x", "31"), "x");
        std::env::remove_var("NO_COLOR");
    }
}
