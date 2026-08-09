import { forwardRef } from "react";

const variants = {
  default: "bg-surface-700 text-surface-200 border border-surface-600",
  primary: "bg-primary-100/30 dark:bg-primary-900/30 text-primary-600 dark:text-primary-400 border-primary-200 dark:border-primary-800",
  success: "bg-success-100/30 dark:bg-success-900/30 text-success-600 dark:text-success-400 border-success-200 dark:border-success-800",
  danger: "bg-danger-100/30 dark:bg-danger-900/30 text-danger-600 dark:text-danger-400 border-danger-200 dark:border-danger-800",
  warning: "bg-warning-100/30 dark:bg-warning-900/30 text-warning-600 dark:text-warning-400 border-warning-200 dark:border-warning-800",
  secondary: "bg-surface-700/40 text-surface-300 border-surface-600",
  outline: "bg-transparent text-surface-300 border-surface-600",
};

const sizes = {
  sm: "px-2 py-0.5 text-xs gap-1",
  md: "px-2.5 py-1 text-xs gap-1.5",
  lg: "px-3 py-1.5 text-sm gap-2",
};

export const Badge = forwardRef(
  ({ variant = "default", size = "md", className = "", children, icon: Icon, dot, ...props }, ref) => (
    <span
      ref={ref}
      className={`
        inline-flex items-center font-medium rounded-full border
        transition-colors duration-150
        ${variants[variant]}
        ${sizes[size]}
        ${className}
      `}
      {...props}
    >
      {dot && <span className="w-1.5 h-1.5 rounded-full bg-current" />}
      {Icon && <Icon className="w-3 h-3" />}
      {children}
    </span>
  )
);

Badge.displayName = "Badge";