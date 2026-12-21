import { TopBar } from "../components/TopBar";
import { CategoryPage } from "../components/CategoryPage";
import { useI18n } from "../lib/i18n";

export default function Gaming() {
  const { t } = useI18n();
  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("nav.gaming")} subtitle="Mesa, GameMode, MangoHud, controller support and shader caches." />
      <div class="flex-1 overflow-y-auto p-6">
        <CategoryPage category="gaming" />
      </div>
    </div>
  );
}
