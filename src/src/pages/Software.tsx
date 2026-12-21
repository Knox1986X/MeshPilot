import { TopBar } from "../components/TopBar";
import { CategoryPage } from "../components/CategoryPage";
import { useI18n } from "../lib/i18n";

export default function Software() {
  const { t } = useI18n();
  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("nav.software")} subtitle="Packages, codecs, browsers, shells and containers — installed only when you ask." />
      <div class="flex-1 overflow-y-auto p-6">
        <CategoryPage category="software" />
      </div>
    </div>
  );
}
