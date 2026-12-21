import { TopBar } from "../components/TopBar";
import { CategoryPage } from "../components/CategoryPage";
import { useI18n } from "../lib/i18n";

export default function Network() {
  const { t } = useI18n();
  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("nav.network")} subtitle="TCP stack, DNS, mirrors and latency — tuned without breaking VPNs or containers." />
      <div class="flex-1 overflow-y-auto p-6">
        <CategoryPage category="network" />
      </div>
    </div>
  );
}
