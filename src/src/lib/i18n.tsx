/**
 * Minimal i18n: two dictionaries, auto-detection from the browser locale and a
 * persisted override. Danish-sized apps do not need a runtime message compiler.
 */

import { createContext, createMemo, createSignal, useContext, type JSX } from "solid-js";

export type Lang = "en" | "ru";

const en = {
  "app.name": "TuxForge",
  "app.tagline": "Universal Linux optimizer",
  "nav.dashboard": "Dashboard",
  "nav.performance": "Performance",
  "nav.drivers": "Drivers",
  "nav.network": "Network",
  "nav.security": "Security",
  "nav.desktop": "Desktop",
  "nav.software": "Software",
  "nav.hardware": "Hardware",
  "nav.gaming": "Gaming",
  "nav.maintenance": "Maintenance",
  "nav.migration": "Migration",
  "nav.benchmarks": "Benchmarks",
  "nav.ai": "AI assistant",
  "nav.settings": "Settings",
  "action.scan": "Scan system",
  "action.rescan": "Rescan",
  "action.scanning": "Scanning…",
  "action.apply": "Apply",
  "action.applySelected": "Apply selected",
  "action.preview": "Preview changes",
  "action.rollback": "Roll back",
  "action.clean": "Clean up",
  "action.install": "Install",
  "action.cancel": "Cancel",
  "action.save": "Save",
  "action.export": "Export",
  "action.import": "Import",
  "common.score": "Score",
  "common.grade": "Grade",
  "common.modules": "modules",
  "common.noFindings": "Nothing to fix here.",
  "common.loading": "Loading…",
  "common.dryRun": "Dry run",
  "common.reboot": "Reboot required",
  "common.risk": "Risk",
  "common.readOnly": "Read-only",
  "common.details": "Details",
  "common.recommended": "Recommended",
  "common.current": "Current",
  "common.empty": "Nothing here yet.",
  "dashboard.title": "System health",
  "dashboard.subtitle": "Detected hardware, distribution and the state of every optimisation.",
  "dashboard.categories": "Score breakdown",
  "dashboard.issues": "Open issues",
  "dashboard.quick": "Quick actions",
  "dashboard.hardware": "Hardware",
  "dashboard.recent": "Recent changes",
  "drivers.title": "Devices & drivers",
  "drivers.subtitle": "Every PCI and USB device with the driver in use and the one it should use.",
  "drivers.attention": "need attention",
  "drivers.installAll": "Install recommended",
  "network.title": "Network",
  "network.dns": "DNS",
  "network.mirrors": "Mirrors",
  "security.title": "Security",
  "security.firewall": "Firewall",
  "security.hardening": "Hardening",
  "desktop.title": "Desktop",
  "desktop.theme": "Theme",
  "software.title": "Software",
  "hardware.title": "Hardware",
  "gaming.title": "Gaming",
  "maintenance.title": "Maintenance",
  "maintenance.reclaimable": "Reclaimable space",
  "migration.title": "Migration",
  "migration.export": "Export this machine",
  "migration.import": "Import a profile",
  "migration.snapshots": "Restore points",
  "benchmarks.title": "Benchmarks",
  "benchmarks.run": "Run benchmark",
  "benchmarks.history": "History",
  "benchmarks.compare": "Before → after",
  "ai.title": "AI assistant",
  "ai.subtitle": "Local analysis of your logs. Nothing is sent anywhere.",
  "ai.disabled": "Local model disabled",
  "ai.enabled": "Connected to Ollama",
  "ai.ask": "Ask about this system",
  "ai.placeholder": "Why is my Wi-Fi slow? What should I tune first?",
  "settings.title": "Settings",
  "settings.language": "Interface language",
  "settings.theme": "Theme",
  "settings.backups": "Backups",
  "settings.logs": "Log",
  "settings.ai": "Local AI",
  "settings.profile": "Default profile",
  "settings.dryRun": "Preview by default",
  "settings.explain": "Explain every change",
  "settings.caution": "Everything TuxForge writes is backed up first and can be rolled back.",
  "toast.scanDone": "Scan finished",
  "toast.applied": "Changes applied",
  "toast.preview": "Preview complete — nothing was written",
  "toast.rolledBack": "Rolled back",
  "toast.error": "Something went wrong",
  "toast.demo": "Browser preview: changes are simulated",
};

const ru: Record<keyof typeof en, string> = {
  "app.name": "TuxForge",
  "app.tagline": "Универсальный оптимизатор Linux",
  "nav.dashboard": "Обзор",
  "nav.performance": "Производительность",
  "nav.drivers": "Драйверы",
  "nav.network": "Сеть",
  "nav.security": "Безопасность",
  "nav.desktop": "Рабочий стол",
  "nav.software": "ПО",
  "nav.hardware": "Оборудование",
  "nav.gaming": "Игры",
  "nav.maintenance": "Обслуживание",
  "nav.migration": "Миграция",
  "nav.benchmarks": "Тесты",
  "nav.ai": "ИИ-помощник",
  "nav.settings": "Настройки",
  "action.scan": "Сканировать",
  "action.rescan": "Повторить",
  "action.scanning": "Сканирование…",
  "action.apply": "Применить",
  "action.applySelected": "Применить выбранное",
  "action.preview": "Предпросмотр",
  "action.rollback": "Откатить",
  "action.clean": "Очистить",
  "action.install": "Установить",
  "action.cancel": "Отмена",
  "action.save": "Сохранить",
  "action.export": "Экспорт",
  "action.import": "Импорт",
  "common.score": "Оценка",
  "common.grade": "Класс",
  "common.modules": "модулей",
  "common.noFindings": "Здесь нечего исправлять.",
  "common.loading": "Загрузка…",
  "common.dryRun": "Пробный запуск",
  "common.reboot": "Требуется перезагрузка",
  "common.risk": "Риск",
  "common.readOnly": "Только чтение",
  "common.details": "Подробности",
  "common.recommended": "Рекомендуется",
  "common.current": "Сейчас",
  "common.empty": "Пока пусто.",
  "dashboard.title": "Состояние системы",
  "dashboard.subtitle": "Оборудование, дистрибутив и состояние всех оптимизаций.",
  "dashboard.categories": "Разбивка оценки",
  "dashboard.issues": "Найденные проблемы",
  "dashboard.quick": "Быстрые действия",
  "dashboard.hardware": "Оборудование",
  "dashboard.recent": "Последние изменения",
  "drivers.title": "Устройства и драйверы",
  "drivers.subtitle": "Все устройства PCI и USB: текущий драйвер и рекомендуемый.",
  "drivers.attention": "требуют внимания",
  "drivers.installAll": "Установить рекомендуемые",
  "network.title": "Сеть",
  "network.dns": "DNS",
  "network.mirrors": "Зеркала",
  "security.title": "Безопасность",
  "security.firewall": "Файрвол",
  "security.hardening": "Ужесточение",
  "desktop.title": "Рабочий стол",
  "desktop.theme": "Тема",
  "software.title": "ПО",
  "hardware.title": "Оборудование",
  "gaming.title": "Игры",
  "maintenance.title": "Обслуживание",
  "maintenance.reclaimable": "Можно освободить",
  "migration.title": "Миграция",
  "migration.export": "Экспортировать машину",
  "migration.import": "Импортировать профиль",
  "migration.snapshots": "Точки восстановления",
  "benchmarks.title": "Тесты производительности",
  "benchmarks.run": "Запустить тест",
  "benchmarks.history": "История",
  "benchmarks.compare": "До → после",
  "ai.title": "ИИ-помощник",
  "ai.subtitle": "Локальный анализ журнала. Данные никуда не отправляются.",
  "ai.disabled": "Локальная модель выключена",
  "ai.enabled": "Подключено к Ollama",
  "ai.ask": "Спросить о системе",
  "ai.placeholder": "Почему медленный Wi-Fi? С чего начать?",
  "settings.title": "Настройки",
  "settings.language": "Язык интерфейса",
  "settings.theme": "Тема",
  "settings.backups": "Резервные копии",
  "settings.logs": "Журнал",
  "settings.ai": "Локальный ИИ",
  "settings.profile": "Профиль по умолчанию",
  "settings.dryRun": "Сначала предпросмотр",
  "settings.explain": "Объяснять каждое изменение",
  "settings.caution": "Перед любым изменением создаётся резервная копия, откат доступен всегда.",
  "toast.scanDone": "Сканирование завершено",
  "toast.applied": "Изменения применены",
  "toast.preview": "Предпросмотр готов — ничего не записано",
  "toast.rolledBack": "Откат выполнен",
  "toast.error": "Что-то пошло не так",
  "toast.demo": "Веб-предпросмотр: изменения имитируются",
};

export type MessageKey = keyof typeof en;

const dictionaries: Record<Lang, Record<MessageKey, string>> = { en, ru };

export function detectLang(): Lang {
  const stored = typeof localStorage !== "undefined" ? localStorage.getItem("tuxforge.lang") : null;
  if (stored === "en" || stored === "ru") return stored;
  const browser = typeof navigator !== "undefined" ? navigator.language.toLowerCase() : "en";
  return browser.startsWith("ru") ? "ru" : "en";
}

interface I18nValue {
  lang: () => Lang;
  setLang: (lang: Lang) => void;
  t: (key: MessageKey) => string;
}

const I18nContext = createContext<I18nValue>();

export function I18nProvider(props: { children: JSX.Element }) {
  const [lang, setLangSignal] = createSignal<Lang>(detectLang());
  const setLang = (next: Lang) => {
    setLangSignal(next);
    try {
      localStorage.setItem("tuxforge.lang", next);
    } catch {
      /* private mode — the language simply does not persist */
    }
    document.documentElement.lang = next;
  };
  const t = createMemo(() => (key: MessageKey) => dictionaries[lang()][key] ?? key);

  return (
    <I18nContext.Provider value={{ lang, setLang, t: (key) => t()(key) }}>
      {props.children}
    </I18nContext.Provider>
  );
}

export function useI18n(): I18nValue {
  const context = useContext(I18nContext);
  if (!context) throw new Error("useI18n must be used inside I18nProvider");
  return context;
}
