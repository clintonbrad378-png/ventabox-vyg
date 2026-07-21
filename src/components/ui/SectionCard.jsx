export default function SectionCard({ title, icon: Icon, children, className = "", action, footer, contentClassName = "" }) {
  return (
    <div className={`rounded-2xl bg-surface-800/50 border border-surface-700 shadow-sm ${className}`}>
      {(title || action) && (
        <div className="flex items-center justify-between px-6 py-4 border-b border-surface-700">
          <div className="flex items-center gap-2">
            {Icon && <Icon className="w-5 h-5 text-primary-500" />}
            {title && <h3 className="text-sm font-semibold text-surface-100">{title}</h3>}
          </div>
          {action}
        </div>
      )}
      <div className={`p-6 ${contentClassName}`}>
        {children}
      </div>
      {footer && (
        <div className="px-6 py-4 border-t border-surface-700 bg-surface-850/50 rounded-b-2xl">
          {footer}
        </div>
      )}
    </div>
  );
}