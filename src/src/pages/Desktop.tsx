import { TopBar } from "../components/TopBar";
import { CategoryPage } from "../components/CategoryPage";
import { useI18n } from "../lib/i18n";

export default function Desktop() {
  const { t } = useI18n();
  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("nav.desktop")} subtitle="Fonts, themes, compositor and login screen for GNOME, KDE and XFCE." />
      <div class="flex-1 overflow-y-auto p-6">
        <CategoryPage category="desktop" />
      </div>
    </div>
  );
}
