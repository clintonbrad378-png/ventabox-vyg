import { forwardRef } from "react";

export const Button = forwardRef(
  ({ 
    variant = "primary", 
    size = "md", 
    className = "", 
    isLoading, 
    icon: Icon,
    leftIcon: LeftIcon, 
    rightIcon: RightIcon, 
    children, 
    disabled, 
    fullWidth,
    ...props 
  }, ref) => {
    const variants = {
      primary: "bg-primary-600 text-white hover:bg-primary-700 active:bg-primary-800 focus:ring-primary-500/30 border-transparent",
      secondary: "bg-surface-800 text-surface-100 border-surface-600 hover:bg-surface-700 hover:border-surface-500 active:bg-surface-600 focus:ring-surface-500/30",
      outline: "bg-transparent text-surface-300 border-surface-600 hover:bg-surface-800 hover:border-surface-500 hover:text-surface-100 active:bg-surface-700 focus:ring-surface-500/30",
      ghost: "bg-transparent text-surface-400 hover:bg-surface-800 hover:text-surface-100 active:bg-surface-700 focus:ring-surface-500/30 border-transparent",
      danger: "bg-danger-600 text-white hover:bg-danger-700 active:bg-danger-800 focus:ring-danger-500/30 border-transparent",
      success: "bg-success-600 text-white hover:bg-success-700 active:bg-success-800 focus:ring-success-500/30 border-transparent",
    };

    const sizes = {
      sm: "px-3 py-1.5 text-xs gap-1.5",
      md: "px-4 py-2 text-sm gap-2",
      lg: "px-6 py-3 text-base gap-2",
      icon: "p-2",
    };

    const IconComponent = Icon || LeftIcon;

    return (
      <button
        ref={ref}
        disabled={disabled || isLoading}
        className={`
          inline-flex items-center justify-center font-semibold rounded-xl transition-all duration-150
          focus:outline-none focus:ring-2 focus:ring-offset-0 focus:ring-offset-surface-950
          disabled:opacity-50 disabled:cursor-not-allowed
          ${variants[variant]}
          ${sizes[size]}
          ${fullWidth ? "w-full" : ""}
          ${className}
        `}
        {...props}
      >
        {isLoading ? (
          <svg className="animate-spin w-4 h-4" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
            <circle className="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" strokeWidth="3" />
            <path className="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z" />
          </svg>
        ) : (
          <>
            {IconComponent && <IconComponent className="w-4 h-4 shrink-0" />}
            {children}
            {RightIcon && <RightIcon className="w-4 h-4 shrink-0" />}
          </>
        )}
      </button>
    );
  }
);

Button.displayName = "Button";