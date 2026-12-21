export default function PageHeader({ icon: Icon, title, subtitle, actions, children }) {
  return (
    <div className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div className="min-w-0">
        <h2 className="text-2xl sm:text-3xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
          {Icon ? <Icon size={26} strokeWidth={1.8} className="text-primary-500 shrink-0" /> : null}
          <span className="truncate">{title}</span>
        </h2>
        {subtitle ? <p className="text-surface-400 text-sm sm:text-base mt-1">{subtitle}</p> : null}
        {children}
      </div>
      {actions ? <div className="flex flex-wrap gap-2 sm:justify-end">{actions}</div> : null}
    </div>
  );
}
