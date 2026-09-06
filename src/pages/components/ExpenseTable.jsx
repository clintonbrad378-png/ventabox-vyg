import { useState, useMemo } from "react";
import { Filter, ChevronDown, ChevronUp, Check, MinusCircle } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { useLang } from "../../i18n";
import { Button, Input, Select, Badge } from "../../components/ui";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../../components/ui/Table";
import { fmt2, a2 } from "../../utils/numbers";

const CATEGORIAS = [
  { value: "transporte", label: "Transporte" },
  { value: "salarios", label: "Salarios" },
  { value: "impuestos", label: "Impuestos" },
  { value: "alquiler", label: "Alquiler" },
  { value: "servicios", label: "Servicios" },
  { value: "marketing", label: "Marketing" },
  { value: "otros", label: "Otros" },
];

export default function ExpenseTable({
  expenses = [],
  onEdit,
  onDelete,
  onToggleInclude,
  loading = false,
  mermas = [],
  onToggleMermaInclude,
}) {
  const { t } = useLang();
  const [filters, setFilters] = useState({
    search: "",
    categoria: "",
    tipo: "",
    soloIncluidas: false,
  });
  const [sortConfig, setSortConfig] = useState({ key: "fecha", direction: "desc" });
  const [currentPage, setCurrentPage] = useState(1);
  const pageSize = 25;

  const filteredExpenses = useMemo(() => {
    let result = [...expenses];

    if (filters.search) {
      const search = filters.search.toLowerCase();
      result = result.filter(e =>
        e.descripcion?.toLowerCase().includes(search) ||
        e.categoria.toLowerCase().includes(search)
      );
    }
    if (filters.categoria) {
      result = result.filter(e => e.categoria === filters.categoria);
    }
    if (filters.tipo) {
      result = result.filter(e => e.tipo === filters.tipo);
    }
    if (filters.soloIncluidas) {
      result = result.filter(e => e.incluir_en_calculo === 1);
    }

    result.sort((a, b) => {
      let aVal = a[sortConfig.key];
      let bVal = b[sortConfig.key];
      if (typeof aVal === "string") {
        aVal = aVal.toLowerCase();
        bVal = bVal.toLowerCase();
      }
      if (aVal < bVal) return sortConfig.direction === "asc" ? -1 : 1;
      if (aVal > bVal) return sortConfig.direction === "asc" ? 1 : -1;
      return 0;
    });

    return result;
  }, [expenses, filters, sortConfig]);

  const paginatedExpenses = useMemo(() => {
    const start = (currentPage - 1) * pageSize;
    return filteredExpenses.slice(start, start + pageSize);
  }, [filteredExpenses, currentPage]);

  const totalPages = Math.ceil(filteredExpenses.length / pageSize) || 1;

  const handleSort = (key) => {
    setSortConfig(prev => ({
      key,
      direction: prev.key === key && prev.direction === "asc" ? "desc" : "asc",
    }));
  };

  const SortIcon = ({ sortKey }) => {
    if (sortConfig.key !== sortKey) return <ChevronDown className="w-4 h-4 text-surface-500" />;
    return sortConfig.direction === "asc" ? <ChevronUp className="w-4 h-4 text-primary-500" /> : <ChevronDown className="w-4 h-4 text-primary-500" />;
  };

  const catLabel = (cat) => {
    const found = CATEGORIAS.find(c => c.value === cat);
    return found ? t(found.label) : cat;
  };

  const tipoLabel = (tipo) => tipo === "recurring" ? t("Recurrente") : t("Puntual");
  const tipoBadge = (tipo) => tipo === "recurring" ? "warning" : "info";

  if (loading) {
    return (
      <div className="overflow-x-auto rounded-xl border border-surface-700">
        <Table>
          <TableHeader>
            <TableRow>
              <Th>Fecha</Th>
              <Th>Tipo</Th>
              <Th>Categoría</Th>
              <Th>Descripción</Th>
              <Th className="text-right">Monto</Th>
              <Th>Incluir</Th>
              <Th>Acciones</Th>
            </TableRow>
          </TableHeader>
          <TableBody>
            {[1,2,3,4,5].map(i => (
              <TableRow key={i} className="animate-pulse">
                <Td className="h-12 bg-surface-800/50" />
                <Td className="h-12 bg-surface-800/50" />
                <Td className="h-12 bg-surface-800/50" />
                <Td className="h-12 bg-surface-800/50" />
                <Td className="h-12 bg-surface-800/50" />
                <Td className="h-12 bg-surface-800/50" />
                <Td className="h-12 bg-surface-800/50" />
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
    );
  }

  if (paginatedExpenses.length === 0 && mermas.length === 0) {
    return (
      <div className="text-center py-12">
        <Filter className="w-14 h-14 text-surface-600 mx-auto mb-3 opacity-50" />
        <p className="text-surface-500">{t("No hay gastos registrados")}</p>
      </div>
    );
  }

  const totalMonto = filteredExpenses.reduce((sum, e) => sum + (e.monto || 0), 0);
  const totalIncluidas = filteredExpenses.filter(e => e.incluir_en_calculo === 1).reduce((sum, e) => sum + (e.monto || 0), 0);

  return (
    <div className="space-y-4">
      <div className="flex flex-col sm:flex-row gap-4">
        <div className="flex-1 flex items-center gap-2 bg-surface-800 rounded-xl border border-surface-600 focus-within:border-primary-500 transition-colors px-3">
          <Filter size={16} className="text-surface-500 flex-shrink-0" />
          <Input
            value={filters.search}
            onChange={(e) => setFilters(prev => ({ ...prev, search: e.target.value }))}
            placeholder={t("Buscar gastos...")}
            className="flex-1 bg-transparent border-none outline-none text-surface-50 text-sm py-2.5 placeholder:text-surface-500 w-full"
          />
        </div>
        <Select
          value={filters.categoria}
          onChange={(e) => setFilters(prev => ({ ...prev, categoria: e.target.value }))}
          options={[{ value: "", label: t("Todas las categorías") }, ...CATEGORIAS.map(c => ({ value: c.value, label: t(c.label) }))]}
          className="w-full sm:w-40"
        />
        <Select
          value={filters.tipo}
          onChange={(e) => setFilters(prev => ({ ...prev, tipo: e.target.value }))}
          options={[
            { value: "", label: t("Todos los tipos") },
            { value: "one_time", label: t("Puntual") },
            { value: "recurring", label: t("Recurrente") },
          ]}
          className="w-full sm:w-36"
        />
        <label className="flex items-center gap-2 cursor-pointer px-3 py-2 bg-surface-800 rounded-xl border border-surface-600">
          <input
            type="checkbox"
            checked={filters.soloIncluidas}
            onChange={(e) => setFilters(prev => ({ ...prev, soloIncluidas: e.target.checked }))}
            className="accent-primary-500 w-4 h-4"
          />
          <span className="text-sm text-surface-300">{t("Solo incluidas en cálculo")}</span>
        </label>
      </div>

      <div className="overflow-x-auto rounded-xl border border-surface-700">
        <Table>
          <TableHeader>
            <TableRow>
              <Th onClick={() => handleSort("fecha")} className="cursor-pointer">
                <div className="flex items-center gap-1">
                  {t("Fecha")} <SortIcon sortKey="fecha" />
                </div>
              </Th>
              <Th onClick={() => handleSort("tipo")} className="cursor-pointer">
                <div className="flex items-center gap-1">
                  {t("Tipo")} <SortIcon sortKey="tipo" />
                </div>
              </Th>
              <Th onClick={() => handleSort("categoria")} className="cursor-pointer">
                <div className="flex items-center gap-1">
                  {t("Categoría")} <SortIcon sortKey="categoria" />
                </div>
              </Th>
              <Th onClick={() => handleSort("descripcion")} className="cursor-pointer">
                <div className="flex items-center gap-1">
                  {t("Descripción")} <SortIcon sortKey="descripcion" />
                </div>
              </Th>
              <Th onClick={() => handleSort("monto")} className="cursor-pointer text-right">
                <div className="flex items-center gap-1 justify-end">
                  {t("Monto")} <SortIcon sortKey="monto" />
                </div>
              </Th>
              <Th>{t("Incluir")}</Th>
              <Th>{t("Acciones")}</Th>
            </TableRow>
          </TableHeader>
          <TableBody>
            {paginatedExpenses.map((expense) => (
              <TableRow key={expense.id}>
                <Td className="font-mono text-sm">{expense.fecha.split(" ")[0]}</Td>
                <Td><Badge variant={tipoBadge(expense.tipo)} size="sm">{tipoLabel(expense.tipo)}</Badge></Td>
                <Td className="capitalize">{catLabel(expense.categoria)}</Td>
                <Td className="text-surface-400 truncate max-w-xs">{expense.descripcion || "—"}</Td>
                <Td className="text-right font-mono font-semibold text-primary-500">${fmt2(expense.monto)}</Td>
                <Td>
                  <label className="flex items-center justify-center">
                    <input
                      type="checkbox"
                      checked={expense.incluir_en_calculo === 1}
                      onChange={(e) => onToggleInclude?.(expense.id, e.target.checked ? 1 : 0)}
                      className="accent-primary-500 w-4 h-4 cursor-pointer"
                    />
                  </label>
                </Td>
                <Td>
                  <div className="flex items-center gap-1 justify-end">
                    <Button
                      variant="ghost"
                      size="icon"
                      onClick={() => onEdit?.(expense)}
                      aria-label={t("Editar")}
                      className="text-surface-500 hover:text-primary-500"
                    >
                      <ChevronDown size={14} />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      onClick={() => onDelete?.(expense.id)}
                      aria-label={t("Eliminar")}
                      className="text-danger-500 hover:text-danger-400"
                    >
                      <MinusCircle size={14} />
                    </Button>
                  </div>
                </Td>
              </TableRow>
            ))}
            {mermas.map((merma) => (
              <TableRow key={`merma-${merma.id}`} className="bg-warning-500/5 border-warning-500/10">
                <Td className="font-mono text-sm">{merma.created_at.split(" ")[0]}</Td>
                <Td><Badge variant="danger" size="sm">{t("Merma")}</Badge></Td>
                <Td className="capitalize">{t("Mermas")}</Td>
                <Td className="text-surface-400 truncate max-w-xs">{merma.destino || merma.nombre || "—"}</Td>
                <Td className="text-right font-mono font-semibold text-danger-500">${fmt2(merma.precio_costo * merma.cantidad)}</Td>
                <Td>
                  <label className="flex items-center justify-center">
                    <input
                      type="checkbox"
                      checked={merma.incluir_en_calculo === 1}
                      onChange={(e) => onToggleMermaInclude?.(merma.id, e.target.checked ? 1 : 0)}
                      className="accent-primary-500 w-4 h-4 cursor-pointer"
                    />
                  </label>
                </Td>
                <Td>
                  <span className="text-xs text-surface-500">{t("Desde Mermas")}</span>
                </Td>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>

      <div className="flex items-center justify-between">
        <div className="text-sm text-surface-500">
          {t("Total filtrado:")} <span className="font-mono text-primary-500">${fmt2(totalMonto)}</span>
          {t(" · Incluidas:")} <span className="font-mono text-success-500">${fmt2(totalIncluidas)}</span>
          {t(" · Registros:")} <span className="font-mono">{filteredExpenses.length + mermas.length}</span>
        </div>
        {totalPages > 1 && (
          <div className="flex items-center gap-2">
            <Button variant="ghost" size="sm" onClick={() => setCurrentPage(p => Math.max(1, p - 1))} disabled={currentPage === 1}>
              <ChevronDown className="w-4 h-4" />
            </Button>
            <span className="text-sm text-surface-300 font-mono">
              {currentPage} / {totalPages}
            </span>
            <Button variant="ghost" size="sm" onClick={() => setCurrentPage(p => Math.min(totalPages, p + 1))} disabled={currentPage === totalPages}>
              <ChevronUp className="w-4 h-4" />
            </Button>
          </div>
        )}
      </div>
    </div>
  );
}