export default function EmptyState({ icon: Icon, title, message, action }) {
  return (
    <div className="text-center py-10 px-4">
      {Icon ? (
        <div className="mx-auto mb-3 w-14 h-14 rounded-2xl bg-surface-800 border border-surface-700 flex items-center justify-center">
          <Icon className="w-7 h-7 text-surface-400" />
        </div>
      ) : null}
      {title ? <p className="text-surface-100 font-semibold text-base">{title}</p> : null}
      {message ? <p className="text-surface-500 text-sm mt-1 max-w-md mx-auto">{message}</p> : null}
      {action ? <div className="mt-4 flex justify-center">{action}</div> : null}
    </div>
  );
}
