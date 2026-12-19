import { forwardRef } from "react";

export const Input = forwardRef(
  ({ label, error, hint, className = "", id, type = "text", ...props }, ref) => {
    const inputId = id || label?.toLowerCase().replace(/\s+/g, "-");
    const errorId = error ? `${inputId}-error` : undefined;
    const hintId = hint ? `${inputId}-hint` : undefined;
    
    return (
      <div className="w-full">
        {label && (
          <label htmlFor={inputId} className="block text-xs font-medium text-surface-300 mb-1.5">
            {label}
          </label>
        )}
        <input
          ref={ref}
          id={inputId}
          type={type}
          aria-invalid={error ? "true" : "false"}
          aria-describedby={[errorId, hintId].filter(Boolean).join(" ") || undefined}
          className={`
            w-full rounded-xl border bg-surface-900/50 dark:bg-surface-950/50
            text-surface-50 placeholder:text-surface-500
            transition-all duration-150
            px-4 py-2.5 text-sm
            ${error
              ? "border-danger-500 focus:border-danger-500 focus:ring-2 focus:ring-danger-500/20"
              : "border-surface-600 hover:border-surface-500 focus:border-primary-500 focus:ring-2 focus:ring-primary-500/20"
            }
            ${className}
            disabled:opacity-50 disabled:cursor-not-allowed
          `}
          {...props}
        />
        {error && (
          <p id={errorId} className="mt-1.5 text-xs text-danger-500 flex items-center gap-1" role="alert">
            <svg className="w-3 h-3 flex-shrink-0" fill="currentColor" viewBox="0 0 20 20">
              <path fillRule="evenodd" d="M18 10a8 8 0 11-16 0 8 8 0 0116 0zm-7 4a1 1 0 11-2 0 1 1 0 012 0zm-1-9a1 1 0 00-1 1v4a1 1 0 102 0V6a1 1 0 00-1-1z" clipRule="evenodd" />
            </svg>
            {error}
          </p>
        )}
        {hint && !error && (
          <p id={hintId} className="mt-1.5 text-xs text-surface-500">
            {hint}
          </p>
        )}
      </div>
    );
  }
);

Input.displayName = "Input";

export const Textarea = forwardRef(
  ({ label, error, hint, className = "", id, rows = 3, ...props }, ref) => {
    const inputId = id || label?.toLowerCase().replace(/\s+/g, "-");
    const errorId = error ? `${inputId}-error` : undefined;
    const hintId = hint ? `${inputId}-hint` : undefined;
    
    return (
      <div className="w-full">
        {label && (
          <label htmlFor={inputId} className="block text-xs font-medium text-surface-300 mb-1.5">
            {label}
          </label>
        )}
        <textarea
          ref={ref}
          id={inputId}
          rows={rows}
          aria-invalid={error ? "true" : "false"}
          aria-describedby={[errorId, hintId].filter(Boolean).join(" ") || undefined}
          className={`
            w-full rounded-xl border bg-surface-900/50 dark:bg-surface-950/50
            text-surface-50 placeholder:text-surface-500 resize-y min-h-[80px]
            transition-all duration-150
            px-4 py-2.5 text-sm
            ${error
              ? "border-danger-500 focus:border-danger-500 focus:ring-2 focus:ring-danger-500/20"
              : "border-surface-600 hover:border-surface-500 focus:border-primary-500 focus:ring-2 focus:ring-primary-500/20"
            }
            ${className}
            disabled:opacity-50 disabled:cursor-not-allowed
          `}
          {...props}
        />
        {error && (
          <p id={errorId} className="mt-1.5 text-xs text-danger-500 flex items-center gap-1" role="alert">
            <svg className="w-3 h-3 flex-shrink-0" fill="currentColor" viewBox="0 0 20 20">
              <path fillRule="evenodd" d="M18 10a8 8 0 11-16 0 8 8 0 0116 0zm-7 4a1 1 0 11-2 0 1 1 0 012 0zm-1-9a1 1 0 00-1 1v4a1 1 0 102 0V6a1 1 0 00-1-1z" clipRule="evenodd" />
            </svg>
            {error}
          </p>
        )}
        {hint && !error && (
          <p id={hintId} className="mt-1.5 text-xs text-surface-500">
            {hint}
          </p>
        )}
      </div>
    );
  }
);

Textarea.displayName = "Textarea";

export const Select = forwardRef(
  ({ label, error, hint, className = "", id, options, placeholder, ...props }, ref) => {
    const inputId = id || label?.toLowerCase().replace(/\s+/g, "-");
    const errorId = error ? `${inputId}-error` : undefined;
    const hintId = hint ? `${inputId}-hint` : undefined;
    
    return (
      <div className="w-full">
        {label && (
          <label htmlFor={inputId} className="block text-xs font-medium text-surface-300 mb-1.5">
            {label}
          </label>
        )}
        <select
          ref={ref}
          id={inputId}
          aria-invalid={error ? "true" : "false"}
          aria-describedby={[errorId, hintId].filter(Boolean).join(" ") || undefined}
          className={`
            w-full rounded-xl border bg-surface-900/50 dark:bg-surface-950/50
            text-surface-50
            transition-all duration-150
            px-4 py-2.5 text-sm appearance-none
            bg-[url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' fill='none' viewBox='0 0 20 20'%3E%3Cpath stroke='%2394a3b8' stroke-linecap='round' stroke-linejoin='round' stroke-width='1.5' d='M6 8l4 4 4-4'/%3E%3C/svg%3E")] bg-right-3 bg-no-repeat pr-10
            ${error
              ? "border-danger-500 focus:border-danger-500 focus:ring-2 focus:ring-danger-500/20"
              : "border-surface-600 hover:border-surface-500 focus:border-primary-500 focus:ring-2 focus:ring-primary-500/20"
            }
            ${className}
            disabled:opacity-50 disabled:cursor-not-allowed
          `}
          {...props}
        >
          {placeholder && <option value="" disabled>{placeholder}</option>}
          {options.map(opt => (
            <option key={opt.value} value={opt.value} disabled={!!opt.disabled}>
              {opt.label}
            </option>
          ))}
        </select>
        {error && (
          <p id={errorId} className="mt-1.5 text-xs text-danger-500 flex items-center gap-1" role="alert">
            <svg className="w-3 h-3 flex-shrink-0" fill="currentColor" viewBox="0 0 20 20">
              <path fillRule="evenodd" d="M18 10a8 8 0 11-16 0 8 8 0 0116 0zm-7 4a1 1 0 11-2 0 1 1 0 012 0zm-1-9a1 1 0 00-1 1v4a1 1 0 102 0V6a1 1 0 00-1-1z" clipRule="evenodd" />
            </svg>
            {error}
          </p>
        )}
        {hint && !error && (
          <p id={hintId} className="mt-1.5 text-xs text-surface-500">
            {hint}
          </p>
        )}
      </div>
    );
  }
);

Select.displayName = "Select";