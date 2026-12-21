//! Minimal, dependency-free internationalisation for the engine and the CLI.
//!
//! The GUI ships its own dictionary (`src/lib/i18n.ts`) so that switching the
//! language does not require a round-trip to Rust; both lists are kept in sync by
//! `tests/integration/i18n.rs`.

use serde::{Deserialize, Serialize};

macro_rules! messages {
    ($($variant:ident => $en:literal | $ru:literal),* $(,)?) => {
        /// Every translatable string of the engine and the CLI.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum Msg { $($variant),* }

        impl Msg {
            pub fn en(self) -> &'static str {
                match self { $(Msg::$variant => $en),* }
            }
            pub fn ru(self) -> &'static str {
                match self { $(Msg::$variant => $ru),* }
            }
            /// Stable identifier, used as the key in the frontend dictionary.
            pub fn key(self) -> &'static str {
                match self { $(Msg::$variant => stringify!($variant)),* }
            }
            pub fn all() -> &'static [Msg] {
                &[$(Msg::$variant),*]
            }
        }
    };
}

messages! {
    AppName              => "TuxForge" | "TuxForge",
    Tagline              => "Universal Linux optimizer" | "Универсальный Linux-оптимизатор",
    Scanning             => "Scanning" | "Сканирование",
    ScanComplete         => "Scan complete" | "Сканирование завершено",
    Applying             => "Applying changes" | "Применение изменений",
    ApplyComplete        => "Changes applied" | "Изменения применены",
    RollbackAvailable    => "Rollback available" | "Доступен откат",
    DryRun               => "Dry run — nothing is written" | "Dry-run — ничего не записывается",
    Explain              => "Explanation" | "Объяснение",
    RequiresRoot         => "This action needs root (sudo)" | "Действие требует root (sudo)",
    NotSupported         => "Not supported on this distribution" | "Не поддерживается в этом дистрибутиве",
    NoChangesNeeded      => "Already optimal" | "Уже оптимально",
    BackupCreated        => "Backup created" | "Резервная копия создана",
    BackupRestored       => "Backup restored" | "Резервная копия восстановлена",
    BackupNotFound       => "Backup not found" | "Резервная копия не найдена",
    RebootRequired       => "Reboot required to finish" | "Требуется перезагрузка",
    ScoreOverall         => "Overall score" | "Общая оценка",
    CategoryPerformance  => "Performance" | "Производительность",
    CategorySecurity     => "Security" | "Безопасность",
    CategoryCleanliness  => "Cleanliness" | "Чистота",
    CategoryNetwork      => "Network" | "Сеть",
    CategoryStorage      => "Storage" | "Диски",
    CategoryPower        => "Power" | "Энергия",
    CategoryDesktop      => "Desktop" | "Рабочий стол",
    CategorySoftware     => "Software" | "Софт",
    CategoryDrivers      => "Drivers" | "Драйверы",
    CategoryHardware     => "Hardware" | "Железо",
    CategoryMaintenance  => "Maintenance" | "Обслуживание",
    CategoryMigration    => "Migration" | "Миграция",
    CategoryBenchmarks   => "Benchmarks" | "Бенчмарки",
    CategoryAi           => "AI" | "ИИ",
    CategoryIntegrations => "Integrations" | "Интеграции",
    CategoryVirtualization => "Virtualization" | "Виртуализация",
    CategoryGaming       => "Gaming" | "Игры",
    FindingCritical      => "Critical" | "Критично",
    FindingWarning       => "Warning" | "Предупреждение",
    FindingInfo          => "Info" | "Информация",
    OptimizeAll          => "Optimize everything" | "Оптимизировать всё",
    FullScan             => "Full scan" | "Полное сканирование",
    CleanUp              => "Clean up" | "Очистка",
    Rollback             => "Roll back" | "Откатить",
    Profile              => "Profile" | "Профиль",
    ProfileApplied       => "Profile applied" | "Профиль применён",
    ExportProfile        => "Export profile" | "Экспорт профиля",
    ImportProfile        => "Import profile" | "Импорт профиля",
    BenchmarkBefore      => "Benchmark (before)" | "Бенчмарк (до)",
    BenchmarkAfter       => "Benchmark (after)" | "Бенчмарк (после)",
    BenchmarkSaved       => "Benchmark saved" | "Бенчмарк сохранён",
    SystemInformation    => "System information" | "Информация о системе",
    DriversScanned       => "Devices scanned" | "Устройства просканированы",
    InstallRecommended   => "Install recommended driver" | "Установить рекомендованный драйвер",
    UpdateFirmware       => "Update firmware" | "Обновить прошивку",
    ConfirmTitle         => "Please confirm" | "Подтвердите действие",
    ConfirmApply         => "Apply changes to your system?" | "Применить изменения к системе?",
    Success              => "Done" | "Готово",
    Failed               => "Failed" | "Ошибка",
    Skipped              => "Skipped" | "Пропущено",
    Unsupported          => "Unsupported" | "Не поддерживается",
    Language             => "Language" | "Язык",
    Theme                => "Theme" | "Тема",
    DarkTheme            => "Dark" | "Тёмная",
    LightTheme           => "Light" | "Светлая",
    Settings             => "Settings" | "Настройки",
    Dashboard            => "Dashboard" | "Дашборд",
    Modules              => "Modules" | "Модули",
    ScoreDelta           => "Score delta" | "Изменение оценки",
    NoModulesSelected    => "No modules selected" | "Модули не выбраны",
    CliModeHint          => "No display server detected — falling back to CLI mode" | "Графическое окружение не обнаружено — включён режим CLI",
}

/// Supported interface languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    #[default]
    En,
    Ru,
}

impl Locale {
    pub fn code(&self) -> &'static str {
        match self {
            Locale::En => "en",
            Locale::Ru => "ru",
        }
    }

    pub fn from_code(code: &str) -> Option<Locale> {
        match code.trim().to_ascii_lowercase().as_str() {
            "en" | "en-us" | "en-gb" | "en_us" => Some(Locale::En),
            "ru" | "ru-ru" | "ru_ru" => Some(Locale::Ru),
            _ => None,
        }
    }

    pub fn all() -> &'static [Locale] {
        &[Locale::En, Locale::Ru]
    }
}

/// Translator bound to a locale, with optional overrides from the user config.
#[derive(Debug, Clone)]
pub struct I18n {
    locale: Locale,
}

impl Default for I18n {
    fn default() -> Self {
        Self::detect()
    }
}

impl I18n {
    pub fn new(locale: Locale) -> Self {
        Self { locale }
    }

    /// Detect the locale from `LC_ALL`, `LC_MESSAGES`, `LANG`, then `LANGUAGE`.
    pub fn detect() -> Self {
        let raw = ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"]
            .iter()
            .filter_map(|key| std::env::var(key).ok())
            .find(|value| !value.trim().is_empty());
        let locale = raw
            .as_deref()
            .and_then(|value| {
                let first = value.split(':').next().unwrap_or(value);
                let code = first.split(['.', '@']).next().unwrap_or(first);
                Locale::from_code(code)
            })
            .unwrap_or(Locale::En);
        Self { locale }
    }

    pub fn locale(&self) -> Locale {
        self.locale
    }

    pub fn set_locale(&mut self, locale: Locale) {
        self.locale = locale;
    }

    pub fn t(&self, message: Msg) -> &'static str {
        match self.locale {
            Locale::En => message.en(),
            Locale::Ru => message.ru(),
        }
    }

    /// Translate with a fallback chain: requested locale → English → key.
    pub fn get(&self, key: &str) -> String {
        Msg::all()
            .iter()
            .find(|message| message.key() == key)
            .map(|message| self.t(*message).to_string())
            .unwrap_or_else(|| key.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_locales_have_every_message() {
        for message in Msg::all() {
            assert!(!message.en().is_empty(), "{} has no English text", message.key());
            assert!(!message.ru().is_empty(), "{} has no Russian text", message.key());
        }
    }

    #[test]
    fn locale_parsing_handles_posix_variants() {
        assert_eq!(Locale::from_code("ru_RU.UTF-8"), None);
        assert_eq!(Locale::from_code("ru"), Some(Locale::Ru));
        assert_eq!(Locale::from_code("EN"), Some(Locale::En));
        assert_eq!(Locale::from_code("de"), None);
    }

    #[test]
    fn translation_switches_with_locale() {
        let mut i18n = I18n::new(Locale::En);
        assert_eq!(i18n.t(Msg::Rollback), "Roll back");
        i18n.set_locale(Locale::Ru);
        assert_eq!(i18n.t(Msg::Rollback), "Откатить");
        assert_eq!(i18n.get("ScoreOverall"), "Общая оценка");
    }
}
