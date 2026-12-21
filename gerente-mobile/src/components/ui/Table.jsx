import { forwardRef } from "react";

export const Table = forwardRef(
  ({ className = "", children, ...props }, ref) => (
    <div className="overflow-x-auto rounded-xl border border-surface-700">
      <table
        ref={ref}
        className={`w-full text-sm ${className}`}
        {...props}
      >
        {children}
      </table>
    </div>
  )
);
Table.displayName = "Table";

export const TableHeader = forwardRef(
  ({ className = "", children, ...props }, ref) => (
    <thead ref={ref} className={`[&_tr]:border-b [&_tr]:border-surface-700 ${className}`} {...props}>
      {children}
    </thead>
  )
);
TableHeader.displayName = "TableHeader";

export const TableBody = forwardRef(
  ({ className = "", children, ...props }, ref) => (
    <tbody ref={ref} className={`[&_tr:last-child]:border-0 ${className}`} {...props}>
      {children}
    </tbody>
  )
);
TableBody.displayName = "TableBody";

export const TableFooter = forwardRef(
  ({ className = "", children, ...props }, ref) => (
    <tfoot ref={ref} className={`[&_tr]:border-t [&_tr]:border-surface-700 bg-surface-800/50 ${className}`} {...props}>
      {children}
    </tfoot>
  )
);
TableFooter.displayName = "TableFooter";

export const TableRow = forwardRef(
  ({ className = "", isClickable, children, ...props }, ref) => (
    <tr
      ref={ref}
      className={`border-b border-surface-700/50 hover:bg-surface-800/50 transition-colors ${isClickable ? "cursor-pointer" : ""} ${className}`}
      {...props}
    >
      {children}
    </tr>
  )
);
TableRow.displayName = "TableRow";

export const TableHead = forwardRef(
  ({ className = "", align, children, ...props }, ref) => (
    <th
      ref={ref}
      className={`px-4 py-3 font-semibold text-surface-400 text-left ${align === "right" && "text-right"} ${className}`}
      {...props}
    >
      {children}
    </th>
  )
);
TableHead.displayName = "TableHead";

export const TableCell = forwardRef(
  ({ className = "", align, children, ...props }, ref) => (
    <td
      ref={ref}
      className={`px-4 py-3 text-surface-300 ${align === "right" && "text-right"} ${className}`}
      {...props}
    >
      {children}
    </td>
  )
);
TableCell.displayName = "TableCell";