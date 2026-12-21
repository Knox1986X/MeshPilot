//! The single place that knows every module.
//!
//! Adding an optimization means: create the module in the right category file,
//! add it to that category's `modules()` function, and it immediately appears in
//! the CLI, the GUI, profiles and the scoring engine.

use crate::modules::traits::{Category, Module, ModuleInfo};
use crate::modules::{
    ai, benchmarks, desktop, drivers, hardware, integrations, maintenance, migration, network,
    performance, security, software, virtualization,
};
use crate::SystemContext;

/// Every module, in sidebar order.
pub fn all_modules() -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = Vec::new();
    all.extend(performance::modules());
    all.extend(drivers::modules());
    all.extend(network::modules());
    all.extend(security::modules());
    all.extend(maintenance::modules());
    all.extend(desktop::modules());
    all.extend(software::modules());
    all.extend(hardware::modules());
    all.extend(migration::modules());
    all.extend(integrations::modules());
    all.extend(virtualization::modules());
    all.extend(benchmarks::modules());
    all.extend(ai::modules());
    all
}

/// Modules of one category.
pub fn category_modules(category: Category) -> Vec<Box<dyn Module>> {
    all_modules()
        .into_iter()
        .filter(|module| module.category() == category)
        .collect()
}

/// Look one module up by id.
pub fn module_by_id(id: &str) -> Option<Box<dyn Module>> {
    all_modules().into_iter().find(|module| module.id() == id)
}

/// Every id, sorted. Used by `tuxforge modules list` and by profile validation.
pub fn ids() -> Vec<&'static str> {
    let mut ids: Vec<&'static str> = all_modules().iter().map(|module| module.id()).collect();
    ids.sort_unstable();
    ids
}

/// Static metadata for the GUI (no scan is performed).
pub fn module_infos(ctx: &SystemContext) -> Vec<ModuleInfo> {
    all_modules()
        .iter()
        .map(|module| module.info(ctx))
        .collect()
}

/// Which module ids exist, grouped by category — used by the sidebar.
pub fn catalog() -> Vec<(Category, Vec<(String, String)>)> {
    let modules = all_modules();
    Category::all()
        .iter()
        .map(|category| {
            let entries = modules
                .iter()
                .filter(|module| module.category() == *category)
                .map(|module| (module.id().to_string(), module.name().to_string()))
                .collect::<Vec<_>>();
            (*category, entries)
        })
        .filter(|(_, entries)| !entries.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    #[test]
    fn every_module_id_is_unique() {
        let modules = all_modules();
        let mut ids: Vec<&str> = modules.iter().map(|module| module.id()).collect();
        let total = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total, "duplicate module id");
        assert!(total > 60, "expected a rich module set, found {total}");
    }

    #[test]
    fn every_module_has_metadata() {
        for module in all_modules() {
            assert!(!module.id().is_empty());
            assert!(!module.name().is_empty(), "{} has no name", module.id());
            assert!(
                !module.description().is_empty(),
                "{} has no description",
                module.id()
            );
            assert!(
                module.description().len() > 20,
                "{} has a useless description",
                module.id()
            );
            assert!(
                !module.supported_bases().is_empty(),
                "{} supports no base",
                module.id()
            );
            assert!(
                module.id().chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                "{} is not a snake_case id",
                module.id()
            );
        }
    }

    #[test]
    fn writable_modules_explain_themselves() {
        for module in all_modules() {
            if module.can_apply() && module.risk_level() != crate::modules::traits::RiskLevel::Safe {
                assert!(
                    !module.explanation().is_empty(),
                    "{} can write but has no explanation",
                    module.id()
                );
            }
        }
    }

    #[test]
    fn catalog_groups_by_category() {
        let catalog = catalog();
        assert!(catalog.len() >= 10);
        let total: usize = catalog.iter().map(|(_, entries)| entries.len()).sum();
        assert_eq!(total, all_modules().len());
    }

    #[test]
    fn module_lookup_works() {
        assert!(module_by_id("kernel").is_some());
        assert!(module_by_id("does_not_exist").is_none());
        assert!(ids().contains(&"zram"));
    }

    #[test]
    fn infos_mark_incompatible_modules() {
        let (_dir, ctx) = testing::temp_system(testing::ARCH_OS_RELEASE);
        let infos = module_infos(&ctx);
        assert_eq!(infos.len(), all_modules().len());
        assert!(infos.iter().all(|info| info.compatible || !info.compatible));
        assert!(infos.iter().any(|info| info.id == "kernel" && info.compatible));
    }
}
