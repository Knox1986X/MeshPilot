import { TopBar } from "../components/TopBar";
import { CategoryPage } from "../components/CategoryPage";
import { useI18n } from "../lib/i18n";

export default function Performance() {
  const { t } = useI18n();
  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("nav.performance")} subtitle="Every CPU, memory, kernel and I/O optimisation with its current value and the recommended one." />
      <div class="flex-1 overflow-y-auto p-6">
        <CategoryPage category="performance" />
      </div>
    </div>
  );
}
