import { TopBar } from "../components/TopBar";
import { CategoryPage } from "../components/CategoryPage";
import { useI18n } from "../lib/i18n";

export default function Security() {
  const { t } = useI18n();
  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("nav.security")} subtitle="Firewall, sysctl hardening, privacy and open ports. Nothing is closed without telling you." />
      <div class="flex-1 overflow-y-auto p-6">
        <CategoryPage category="security" />
      </div>
    </div>
  );
}
