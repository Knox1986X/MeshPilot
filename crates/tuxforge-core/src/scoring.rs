//! System scoring: module scans → category scores → one 0–100 number.
//!
//! Weights live in [`Category::weight`]. Categories with weight 0 (benchmarks,
//! AI, migration…) are informational and never drag the score down.

use serde::{Deserialize, Serialize};

use crate::modules::traits::Category;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryScore {
    pub category: Category,
    pub label: String,
    pub icon: String,
    pub score: u8,
    pub modules: u32,
    pub weight: f32,
    /// Lowest scoring module in this category, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weakest_module: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemScore {
    pub overall: u8,
    pub grade: String,
    pub categories: Vec<CategoryScore>,
    pub modules: u32,
    /// When the score was computed (RFC 3339).
    pub computed_at: String,
}

impl SystemScore {
    /// `results` is the (category, module id, score) triple produced by a scan.
    pub fn compute(results: &[(Category, String, u8)]) -> SystemScore {
        let mut categories: Vec<CategoryScore> = Vec::new();

        for category in Category::all() {
            let in_category: Vec<&(Category, String, u8)> = results
                .iter()
                .filter(|(candidate, _, _)| candidate == category)
                .collect();
            if in_category.is_empty() {
                continue;
            }
            let sum: u32 = in_category.iter().map(|(_, _, score)| *score as u32).sum();
            let average = (sum / in_category.len() as u32) as u8;
            let weakest = in_category
                .iter()
                .min_by_key(|(_, _, score)| *score)
                .map(|(_, id, _)| id.clone());
            categories.push(CategoryScore {
                category: *category,
                label: category.label().to_string(),
                icon: category.icon().to_string(),
                score: average,
                modules: in_category.len() as u32,
                weight: category.weight(),
                weakest_module: weakest,
            });
        }

        let weighted_sum: f32 = categories
            .iter()
            .map(|category| category.score as f32 * category.weight)
            .sum();
        let total_weight: f32 = categories.iter().map(|category| category.weight).sum();

        let overall = if total_weight > 0.0 {
            (weighted_sum / total_weight).round().clamp(0.0, 100.0) as u8
        } else {
            100
        };

        SystemScore {
            overall,
            grade: grade_for(overall).to_string(),
            categories,
            modules: results.len() as u32,
            computed_at: chrono::Utc::now().to_rfc3339(),
        }
    }

    pub fn category(&self, category: Category) -> Option<&CategoryScore> {
        self.categories
            .iter()
            .find(|entry| entry.category == category)
    }

    pub fn category_score(&self, category: Category) -> u8 {
        self.category(category).map(|entry| entry.score).unwrap_or(100)
    }

    /// Positive when `self` is better than `previous`.
    pub fn delta(&self, previous: &SystemScore) -> i16 {
        self.overall as i16 - previous.overall as i16
    }

    /// Per-category diff "before → after", for the dashboard chart.
    pub fn category_delta(&self, previous: &SystemScore) -> Vec<(Category, u8, u8)> {
        self.categories
            .iter()
            .map(|entry| {
                (
                    entry.category,
                    previous.category_score(entry.category),
                    entry.score,
                )
            })
            .collect()
    }
}

/// Letter grade shown next to the gauge.
pub fn grade_for(score: u8) -> &'static str {
    match score {
        95..=100 => "A+",
        88..=94 => "A",
        80..=87 => "B+",
        70..=79 => "B",
        60..=69 => "C",
        45..=59 => "D",
        30..=44 => "E",
        _ => "F",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(category: Category, id: &str, score: u8) -> (Category, String, u8) {
        (category, id.to_string(), score)
    }

    #[test]
    fn averages_within_a_category() {
        let score = SystemScore::compute(&[
            hit(Category::Performance, "kernel", 80),
            hit(Category::Performance, "memory", 60),
        ]);
        assert_eq!(score.category_score(Category::Performance), 70);
        assert_eq!(score.modules, 2);
    }

    #[test]
    fn informational_categories_do_not_affect_the_total() {
        let with_benchmarks = SystemScore::compute(&[
            hit(Category::Performance, "kernel", 100),
            hit(Category::Benchmarks, "system", 0),
        ]);
        let without = SystemScore::compute(&[hit(Category::Performance, "kernel", 100)]);
        assert_eq!(with_benchmarks.overall, 100);
        assert_eq!(with_benchmarks.overall, without.overall);
    }

    #[test]
    fn security_and_performance_outweigh_desktop() {
        let bad_security = SystemScore::compute(&[
            hit(Category::Security, "hardening", 0),
            hit(Category::Desktop, "fonts", 100),
        ]);
        let bad_desktop = SystemScore::compute(&[
            hit(Category::Security, "hardening", 100),
            hit(Category::Desktop, "fonts", 0),
        ]);
        assert!(bad_security.overall < bad_desktop.overall);
    }

    #[test]
    fn empty_results_score_100_and_do_not_panic() {
        let score = SystemScore::compute(&[]);
        assert_eq!(score.overall, 100);
        assert_eq!(score.grade, "A+");
        assert!(score.categories.is_empty());
    }

    #[test]
    fn deltas_and_grades_work() {
        let before = SystemScore::compute(&[hit(Category::Performance, "kernel", 40)]);
        let after = SystemScore::compute(&[hit(Category::Performance, "kernel", 90)]);
        assert_eq!(after.delta(&before), 50);
        assert_eq!(grade_for(100), "A+");
        assert_eq!(grade_for(72), "B");
        assert_eq!(grade_for(10), "F");
        assert_eq!(after.category_delta(&before), vec![(Category::Performance, 40, 90)]);
    }

    #[test]
    fn weakest_module_is_reported() {
        let score = SystemScore::compute(&[
            hit(Category::Security, "hardening", 95),
            hit(Category::Security, "privacy", 20),
        ]);
        assert_eq!(
            score.category(Category::Security).unwrap().weakest_module.as_deref(),
            Some("privacy")
        );
    }
}
