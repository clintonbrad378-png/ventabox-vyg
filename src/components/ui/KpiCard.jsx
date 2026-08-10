import { TrendingUp, TrendingDown, Lock } from "lucide-react";
import { useLang } from "../../i18n";

const variants = {
  info: { border: "border-primary-500", iconBg: "bg-primary-100 dark:bg-primary-900/30", iconColor: "text-primary-600 dark:text-primary-400" },
  success: { border: "border-success-500", iconBg: "bg-success-100 dark:bg-success-900/30", iconColor: "text-success-600 dark:text-success-400" },
  warning: { border: "border-warning-500", iconBg: "bg-warning-100 dark:bg-warning-900/30", iconColor: "text-warning-600 dark:text-warning-400" },
  danger: { border: "border-danger-500", iconBg: "bg-danger-100 dark:bg-danger-900/30", iconColor: "text-danger-600 dark:text-danger-400" },
  neutral: { border: "border-surface-600", iconBg: "bg-surface-700", iconColor: "text-surface-400" },
};

export default function KpiCard({ icon: Icon, label, value, variant = "info", disabled = false, trend, format = "currency" }) {
  const s = variants[variant];
  const { t } = useLang();

  function formatted() {
    if (typeof value !== "number") return value;
    if (format === "number") return value.toLocaleString();
    return `$${value.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
  }
  
  return (
    <div
      className={`relative rounded-2xl border-l-4 p-5 transition-colors duration-200 ${
        s.border
      } ${disabled ? "opacity-60" : ""} bg-surface-800/50 border-surface-700 shadow-sm`}
    >
      <div className="flex items-start justify-between gap-4">
        <div className="flex-1 min-w-0">
          <div className="flex items-center gap-2 mb-2">
            <div className={`p-2 rounded-xl ${s.iconBg} ${s.iconColor} flex-shrink-0`}>
              <Icon className="w-5 h-5" strokeWidth={1.8} />
            </div>
            <span className="text-xs font-semibold uppercase tracking-wider text-surface-500 dark:text-surface-400 truncate">
              {label}
            </span>
          </div>
          <p className="text-2xl font-bold font-mono text-surface-50 dark:text-surface-100 tabular-nums">
            {formatted()}
          </p>
          {trend && (
            <div className={`mt-2 flex items-center gap-1 text-xs font-medium ${trend > 0 ? "text-success-500" : trend < 0 ? "text-danger-500" : "text-surface-500"}`}>
              {trend > 0 && <TrendingUp className="w-3 h-3" />}
              {trend < 0 && <TrendingDown className="w-3 h-3" />}
              {trend >= 0 ? "+" : ""}{trend.toFixed(1)}%
              <span className="text-surface-500">{t("vs mes anterior")}</span>
            </div>
          )}
        </div>
      </div>
      {disabled && (
        <div className="absolute inset-0 bg-surface-950/50 rounded-2xl flex items-center justify-center pointer-events-none">
          <Lock className="w-6 h-6 text-surface-600" />
        </div>
      )}
    </div>
  );
}